//! Sea, lakes and rivers on the 10 m main grid.
//!
//! 1. **Water cells** come from the DEM water body mask (when fetched) and
//!    WorldCover's water class.
//! 2. **Sea**: cells marked ocean by the mask, or (without it) the cores of
//!    wide water (60 m or more from land, so rivers are cut off) that touch
//!    the map edge, are at least 1 ha and lie within 3 m of the geoid, grown
//!    back over the water within 70 m. Their median height is local sea
//!    level: the datum offset moves it to 0 m.
//! 3. **Rivers**: HydroRIVERS lines projected, clipped to the map, smoothed
//!    (Chaikin) and resampled every 20 m; width `7.2·Q^0.5` and depth
//!    `0.27·Q^0.39` from mean discharge (Moody & Troutman hydraulic
//!    geometry); one width per reach. Where the water mask shows the
//!    channel, the line is moved onto it (HydroRIVERS sits on a ~450 m
//!    grid) and the width widened toward the channel's.
//! 4. Other water components are **river** when most of their cells lie
//!    along a river line, a **lake** when at least 0.2 ha, else land.
//! 5. **Lakes**: one level each (30th percentile of the cells' heights, as
//!    Copernicus flattens lakes), a bed falling 1:12 from the shore to a
//!    depth from the area, the shore ring raised to the level + 0.3 m.
//! 6. **River surfaces** fall downstream: per reach (largest first), a
//!    180 m running median of the lowest ground across the channel, a
//!    weighted isotonic fit (lake and sea points pinned), capped 0.5 m above
//!    the ground, made monotone, never below the reach downstream at the
//!    junction. Bed = surface - depth.
//! 7. **Carving**: a parabolic channel to the bed; banks within
//!    `max(30 m, width)` of the edge kept dry (surface + 0.4 m) and no
//!    steeper than 1:2.5 from the water, blended out to the ground.
//! 8. **Coast**: sea depth `0.5 + d/60` (a 1:60 shelf) from the shore,
//!    blended into GEBCO between 200 m and 2 km out; land kept at least
//!    0.3 m above the sea (land below that is raised and counted).

use crate::util::{components, distance_to, fit_non_increasing, median, percentile, sample_bilinear, smoothstep, GeoLookup};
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

/// Channel width and depth from mean discharge (m³/s).
pub fn hydraulic_geometry(q: f32) -> (f32, f32) {
    let q = q.max(0.05);
    ((7.2 * q.powf(0.5)).max(3.0), (0.27 * q.powf(0.39)).max(0.4))
}

struct Reach {
    id: u64,
    next_down: u64,
    order: u8,
    q: f32,
    upland: f32,
    width: f32,
    depth: f32,
    pts: Vec<(f64, f64)>,
    surface: Vec<f32>,
}

pub fn apply(site: &mut Site, work: &mut Work, data: &FetchedArea, opts: &ConvertOptions) -> anyhow::Result<()> {
    let spec = site.height.spec;
    let n = spec.len();
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let half = site.area.size_m / 2.0;
    let wbm = work.wbm.as_ref().map(|g| &g.data);

    // 1-2. Water cells, sea, datum.
    let is_water: Vec<bool> = (0..n).map(|k| wbm.is_some_and(|w| w[k] != 0) || site.land_cover.data[k] == land_cover::WATER).collect();
    let on_edge = |k: usize| {
        let (i, j) = (k % nx, k / nx);
        i == 0 || j == 0 || i + 1 == nx || j + 1 == ny
    };
    let to_land = distance_to(spec, &is_water.iter().map(|w| !w).collect::<Vec<_>>());
    let mut sea = vec![false; n];
    match wbm {
        Some(w) => {
            for k in 0..n {
                sea[k] = w[k] == 1;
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
    let (_, other) = components(spec, &rest);
    work.has_sea = !sea_heights.is_empty();
    let offset = if work.has_sea { (-median(&sea_heights)).clamp(-5.0, 5.0) } else { 0.0 };
    for h in &mut site.height.data {
        *h += offset;
    }
    site.height_info.cleanup.push(if work.has_sea {
        format!("datum: local sea level = median of {} sea cells, offset {offset:+.2} m", sea_heights.len())
    } else {
        "datum: no sea on the map, EGM2008 0 m kept".into()
    });

    // 3. Rivers.
    let tm = site.area.projection();
    let mut reaches = Vec::new();
    let mut snapped = (0usize, 0usize);
    for r in &data.rivers {
        let local: Vec<(f64, f64)> = r.points.iter().map(|&(la, lo)| tm.to_local(la, lo)).collect();
        let q = if r.dis_av_cms > 0.0 { r.dis_av_cms } else { 0.01 * r.upland_skm };
        let (width, depth) = hydraulic_geometry(q);
        for piece in clip_runs(&local, half + 100.0) {
            let pts = resample_line(&chaikin(&piece, 2), RIVER_STEP_M);
            // HydroRIVERS lines sit on a ~450 m grid: move them onto the
            // channel the water mask shows, when it shows one.
            let (pts, width) = match snap_to_mask(spec, &rest, &pts, width) {
                Some((p, w, hit)) => {
                    snapped.0 += hit;
                    snapped.1 += p.len();
                    (p, w)
                }
                None => {
                    snapped.1 += pts.len();
                    (pts, width)
                }
            };
            // Stop at the first point in the sea.
            let mut keep = pts.len();
            for (m, &(x, y)) in pts.iter().enumerate() {
                if let Some(k) = cell_at(spec, x, y) {
                    if sea[k] {
                        keep = m + 1;
                        break;
                    }
                }
            }
            if keep >= 2 && !cell_at(spec, pts[0].0, pts[0].1).is_some_and(|k| sea[k]) {
                let pts = pts[..keep].to_vec();
                reaches.push(Reach { id: r.hyriv_id, next_down: r.next_down, order: r.order, q, upland: r.upland_skm, width, depth, surface: vec![0.0; pts.len()], pts });
            }
        }
    }

    // River field: nearest reach point per cell within the bank reach.
    let mut fd = vec![f32::INFINITY; n];
    let mut fr = vec![u32::MAX; n];
    let mut fp = vec![0.0f32; n];
    for (ri, r) in reaches.iter().enumerate() {
        let reach = r.width as f64 / 2.0 + bank_m(r.width) as f64;
        for s in 0..r.pts.len() - 1 {
            let (a, b) = (r.pts[s], r.pts[s + 1]);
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

    // 4. Classify the other water.
    let mut kind = vec![WaterKind::Land as u8; n];
    let mut mask_river = vec![false; n];
    let mut lake_comps = Vec::new();
    let mut ponds = 0usize;
    let mut joined_sea = 0usize;
    for comp in other {
        let along = comp.iter().filter(|&&k| fr[k] != u32::MAX && fd[k] <= reaches[fr[k] as usize].width / 2.0 + 60.0).count();
        if along * 2 >= comp.len() {
            for &k in &comp {
                if fr[k] != u32::MAX {
                    mask_river[k] = true;
                }
            }
        } else if comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| sea[m])) {
            // A bit of water against the sea (estuary, lagoon mouth).
            for &k in &comp {
                sea[k] = true;
            }
            joined_sea += comp.len();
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
    let _ = joined_sea;

    // 5. Lakes.
    let mut in_lake = vec![false; n];
    for c in &lake_comps {
        for &k in c {
            in_lake[k] = true;
        }
    }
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

    // 6. River surfaces, largest first so a tributary meets a fitted river.
    let mut order: Vec<usize> = (0..reaches.len()).collect();
    order.sort_by(|&a, &b| reaches[b].upland.total_cmp(&reaches[a].upland).then(reaches[a].id.cmp(&reaches[b].id)));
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
            let off = r.width as f64 / 2.0;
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
        for v in &mut s {
            *v = v.max(floor);
        }
        reaches[ri].surface = s;
        done[ri] = true;
    }

    // 7. Carve.
    let mut river_cells = 0usize;
    for k in 0..n {
        let ri = fr[k];
        if ri == u32::MAX || sea[k] || in_lake[k] {
            continue;
        }
        let r = &reaches[ri as usize];
        let p = fp[k];
        let m = (p.floor() as usize).min(r.pts.len() - 1);
        let t = p - m as f32;
        let s = r.surface[m] + (r.surface[(m + 1).min(r.pts.len() - 1)] - r.surface[m]) * t;
        let bed = s - r.depth;
        let half_w = r.width / 2.0;
        let d = fd[k];
        let h = &mut site.height.data[k];
        if d <= half_w {
            let u = d / half_w;
            *h = h.min(bed + (s - 0.15 - bed) * u * u);
            kind[k] = WaterKind::River as u8;
            river_cells += 1;
        } else if mask_river[k] {
            *h = h.min(s - 0.5 * r.depth);
            kind[k] = WaterKind::River as u8;
            river_cells += 1;
        } else {
            let target = h.clamp(s + 0.4, s + 0.4 + (d - half_w) * 0.4);
            let w = smoothstep(half_w + bank_m(r.width), half_w, d);
            *h += (target - *h) * w;
        }
    }

    // 8. Coast and sea floor.
    let mut sea_cells = 0usize;
    if work.has_sea {
        let geo = GeoLookup::new(&tm, half + 100.0);
        let from_shore = distance_to(spec, &sea.iter().map(|s| !s).collect::<Vec<_>>());
        for k in 0..n {
            if !sea[k] {
                continue;
            }
            sea_cells += 1;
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
    site.height_info.cleanup.push(format!("lakes: {} flattened to one level each ({ponds} ponds under 0.2 ha left as land)", site.lakes.len()));
    site.height_info.cleanup.push(format!(
        "rivers: {} reaches carved, beds falling downstream ({river_cells} river cells); {} of {} line points moved onto the water mask's channel",
        reaches.len(),
        snapped.0,
        snapped.1
    ));
    if raised > 0 {
        let land = site.water.data.iter().filter(|&&w| w == WaterKind::Land as u8).count().max(1);
        site.notes.push(format!("{raised} land cells ({:.2}%) lay below {LAND_MIN_M} m (low coast, polders) and was raised to it", raised as f64 * 100.0 / land as f64));
    }
    let _ = sea_cells;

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
            stream: r.q < STREAM_FLOW_M3S,
            order: r.order,
            mean_flow_m3s: r.q,
            upstream_area_km2: r.upland,
            points: r.pts.iter().zip(&r.surface).map(|(&(x, y), &s)| RiverPoint { x: x as f32, y: y as f32, width_m: r.width, surface_m: s, bed_m: s - r.depth }).collect(),
        });
    }

    // Inland: lowest water to 0 m if asked.
    if opts.datum == Datum::LowestWater && !work.has_sea {
        let low = site.lakes.iter().map(|l| l.level_m).chain(site.rivers.iter().flat_map(|r| r.points.iter().map(|p| p.surface_m))).fold(f32::INFINITY, f32::min);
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

/// A river line moved onto the mask: points, width, points that found a channel.
type Snapped = (Vec<(f64, f64)>, f32, usize);

/// Move a river line onto the channel the water mask shows. Along each
/// point's normal (out to `4 w + 150 m`, 200..600 m) find the run of
/// non-sea water whose middle is nearest the line; runs much wider than the
/// river (a lake it flows through) do not count. Offsets are filled in
/// between hits and smoothed over ~140 m so the line does not zig-zag.
/// `None` when under a third of the points found a channel (the mask does
/// not show this river: small streams, or no mask). Also returns the width,
/// widened toward the median run width (at most 2.5x).
fn snap_to_mask(spec: GridSpec, water: &[bool], pts: &[(f64, f64)], width: f32) -> Option<Snapped> {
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
    let mut runs_w = Vec::new();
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
                    if w >= 2.0 * step && w <= widest && a > -k && s <= k && best.is_none_or(|(b, _)| mid.abs() < b.abs()) {
                        best = Some((mid, w));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        if let Some((mid, w)) = best {
            off[m] = Some(mid);
            runs_w.push(w as f32);
        }
    }
    let hits = runs_w.len();
    if hits * 3 < n {
        return None;
    }
    // Fill the gaps by interpolation (ends: nearest hit).
    let known: Vec<usize> = (0..n).filter(|&m| off[m].is_some()).collect();
    let mut o = vec![0.0f64; n];
    for m in 0..n {
        o[m] = match off[m] {
            Some(v) => v,
            None => {
                let after = known.partition_point(|&q| q < m);
                match (after.checked_sub(1).map(|i| known[i]), known.get(after).copied()) {
                    (Some(a), Some(b)) => {
                        let t = (m - a) as f64 / (b - a) as f64;
                        off[a].unwrap() * (1.0 - t) + off[b].unwrap() * t
                    }
                    (Some(a), None) => off[a].unwrap(),
                    (None, Some(b)) => off[b].unwrap(),
                    (None, None) => 0.0,
                }
            }
        };
    }
    // Smooth (7 points = 140 m), keep the end points where they were so the
    // reach still meets the map edge and its neighbours.
    let sm: Vec<f64> = (0..n)
        .map(|m| {
            let (a, b) = (m.saturating_sub(3), (m + 4).min(n));
            o[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect();
    let out: Vec<(f64, f64)> = (0..n)
        .map(|m| {
            let (nx, ny) = normal(m);
            let fade = ((m.min(n - 1 - m)) as f64 / 3.0).min(1.0);
            (pts[m].0 + nx * sm[m] * fade, pts[m].1 + ny * sm[m] * fade)
        })
        .collect();
    let w = median(&runs_w).clamp(width, 2.5 * width);
    Some((out, w, hits))
}

/// How far past the channel edge the banks are shaped, metres.
fn bank_m(width: f32) -> f32 {
    width.max(30.0)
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

/// The runs of a polyline inside the square `[-half, half]²`, each with one
/// point either side so the line reaches the edge.
fn clip_runs(pts: &[(f64, f64)], half: f64) -> Vec<Vec<(f64, f64)>> {
    let inside = |p: &(f64, f64)| p.0.abs() <= half && p.1.abs() <= half;
    let mut out = Vec::new();
    let mut m = 0;
    while m < pts.len() {
        if !inside(&pts[m]) {
            m += 1;
            continue;
        }
        let start = m.saturating_sub(1);
        while m < pts.len() && inside(&pts[m]) {
            m += 1;
        }
        let end = (m + 1).min(pts.len());
        if end - start >= 2 {
            out.push(pts[start..end].to_vec());
        }
    }
    out
}

/// Corner cutting, keeping the end points.
fn chaikin(pts: &[(f64, f64)], iters: usize) -> Vec<(f64, f64)> {
    let mut p = pts.to_vec();
    for _ in 0..iters {
        if p.len() < 3 {
            break;
        }
        let mut q = vec![p[0]];
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            q.push((0.75 * a.0 + 0.25 * b.0, 0.75 * a.1 + 0.25 * b.1));
            q.push((0.25 * a.0 + 0.75 * b.0, 0.25 * a.1 + 0.75 * b.1));
        }
        q.push(*p.last().unwrap());
        p = q;
    }
    p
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
    fn snaps_lines_onto_the_mask_channel() {
        // A 60 m wide channel along y = 150, the line drawn along y = 0.
        let spec = GridSpec::centered(2000.0, 10.0);
        let water: Vec<bool> = (0..spec.len())
            .map(|k| {
                let (_, y) = spec.pos((k % spec.nx as usize) as u32, (k / spec.nx as usize) as u32);
                (y - 150.0).abs() <= 30.0
            })
            .collect();
        let pts: Vec<(f64, f64)> = (0..=50).map(|m| (-500.0 + m as f64 * 20.0, 0.0)).collect();
        let (out, w, hits) = snap_to_mask(spec, &water, &pts, 30.0).expect("snapped");
        assert_eq!(hits, pts.len());
        assert!((out[25].1 - 150.0).abs() < 6.0, "middle point at {:?}", out[25]);
        assert!((w - 70.0).abs() <= 10.0, "width {w}");
        // No channel within reach: the line stays.
        let dry = vec![false; spec.len()];
        assert!(snap_to_mask(spec, &dry, &pts, 30.0).is_none());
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
        let runs = clip_runs(&[(-500.0, 0.0), (0.0, 0.0), (10.0, 0.0), (500.0, 0.0), (0.0, 600.0), (0.0, 10.0), (0.0, 20.0)], 100.0);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].len(), 4);
        let c = chaikin(&line, 2);
        assert_eq!(c[0], (0.0, 0.0));
        assert_eq!(*c.last().unwrap(), (100.0, 100.0));
    }
}
