//! Natural coastlines: man-made shore works taken out of the water mask.
//!
//! The player should get the natural coast to build on, not somebody
//! else's port. On the 10 m water mask (before its outline is smoothed):
//!
//! 1. **Thin land in open water** (piers, jetties, breakwaters, quay
//!    fingers, causeways): land narrower than about 100 m, found by a
//!    morphological opening of the land (what a 50 m disc cannot reach).
//!    A piece is taken out only when it looks built: mostly built-up land
//!    cover, or long and thin (at least three times as long as wide) and
//!    not vegetated, with built-up land around it or (a breakwater) very
//!    long, thin and bare. Vegetated pieces, small round islands and sand
//!    spits away from towns stay exactly as they are.
//! 2. **Long strips built into the water** (runways, container quays,
//!    platforms): the same at 260 m, so up to about 520 m wide, with a
//!    stricter test: at least 800 m long, three times as long as wide, with
//!    ruler-straight sides (500 m or more), no more than a quarter woody
//!    vegetation, and built-up on it (30 %) or built-up land at its root (a
//!    bare sand spit is neither).
//! 3. **Thin water in built-up land** (slips, dock basins, marinas): water
//!    narrower than about 100 m, then 300 m, that is a dead end off wider
//!    water, is no longer than 1.2 km (2 km at the wider scale: longer
//!    water is a channel or a river mouth and stays), does not touch the
//!    map edge, is not what the DEM mask calls a river, and whose banks are
//!    mostly built-up. It is filled to the neighbouring shore line.
//! 4. Only with [`CoastMode::RemoveReclaimed`]: **large reclaimed land**:
//!    low (within 3.5 m of the sea), built-up or bare ground behind a
//!    ruler-straight shore of 300 m or more, out to 600 m from that shore.
//!    This is a guess at where the natural shore was; off by default.
//!
//! Heights are not touched here: [`crate::water`] gives removed land the
//! sea floor of its place (the shelf slope from the new shore) and filled
//! water a ground blended from the land around it, so no scar is left.
//!
//! [`longest_straight_run`] measures how ruler-straight a shore is: a
//! natural coast rarely runs straight for more than a few hundred metres.

use crate::util::{components, distance_to, median};
use wi_site::{land_cover, GridSpec, Site, WaterKind};

/// What to do with man-made shore works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoastMode {
    /// Keep the coast as the data shows it.
    Keep,
    /// Take out piers, jetties, breakwaters, quay fingers, runways built
    /// into the water, dock basins and marinas.
    #[default]
    RemoveHarbourWorks,
    /// Also take out large reclaimed land behind straight quays (a guess).
    RemoveReclaimed,
}

impl CoastMode {
    pub const ALL: [CoastMode; 3] = [CoastMode::Keep, CoastMode::RemoveHarbourWorks, CoastMode::RemoveReclaimed];

    /// As the app and the notes say it.
    pub fn label(self) -> &'static str {
        match self {
            CoastMode::Keep => "keep everything",
            CoastMode::RemoveHarbourWorks => "remove harbour works",
            CoastMode::RemoveReclaimed => "also remove large reclaimed land",
        }
    }

    pub fn from_label(s: &str) -> Option<CoastMode> {
        CoastMode::ALL.into_iter().find(|m| m.label() == s)
    }
}

/// Water at least this large is open water (the sea, a harbour, a big
/// lake): shore works are looked for along it, cells.
const OPEN_WATER_CELLS: usize = 10_000;

/// What [`naturalize`] did.
#[derive(Clone, Debug, Default)]
pub struct CoastReport {
    /// Pieces of thin built land taken out, and their area, m².
    pub works: usize,
    pub works_m2: f64,
    /// Long strips (runways, platforms) taken out.
    pub strips: usize,
    pub strips_m2: f64,
    /// Basins and slips filled.
    pub basins: usize,
    pub basins_m2: f64,
    /// Reclaimed land taken out (only in that mode).
    pub reclaimed_m2: f64,
    /// Straight shore of 300 m or more beside built-up land that was left
    /// in place (quay walls), metres.
    pub straight_quay_m: f64,
    /// Cells that were land and are water now.
    pub removed: Vec<bool>,
    /// Cells that were water and are land now.
    pub filled: Vec<bool>,
}

impl CoastReport {
    pub fn changed(&self) -> bool {
        self.works + self.strips + self.basins > 0 || self.reclaimed_m2 > 0.0
    }

    /// One line for the site's notes.
    pub fn note(&self, mode: CoastMode) -> String {
        let ha = |m2: f64| m2 / 1.0e4;
        let quay = if self.straight_quay_m >= 300.0 {
            format!("; {:.1} km of straight shore beside built-up land (quay walls) left in place", self.straight_quay_m / 1000.0)
        } else {
            String::new()
        };
        match mode {
            CoastMode::Keep => format!("coast: man-made shore works kept (setting){quay}"),
            _ if !self.changed() => format!("coast: no man-made shore works found{quay}"),
            _ => {
                let mut s = format!(
                    "coast: man-made shore works removed: {} piers, jetties, breakwaters and quay fingers ({:.1} ha), {} runways or platforms built into the water ({:.1} ha), {} dock basins and marinas filled ({:.1} ha)",
                    self.works,
                    ha(self.works_m2),
                    self.strips,
                    ha(self.strips_m2),
                    self.basins,
                    ha(self.basins_m2)
                );
                if mode == CoastMode::RemoveReclaimed {
                    s.push_str(&format!(", {:.1} ha of low built-up land behind straight quays (reclaimed land, a guess)", ha(self.reclaimed_m2)));
                } else {
                    s.push_str("; large reclaimed land kept");
                }
                s + &quay
            }
        }
    }
}

/// Shape of a set of cells: (length, width) in metres along its principal
/// axes (of a uniform strip with the same spread), and its centre.
fn shape(spec: GridSpec, cells: &[usize]) -> (f64, f64) {
    let nx = spec.nx as usize;
    let d = spec.spacing_m;
    let n = cells.len() as f64;
    let (mut sx, mut sy) = (0.0, 0.0);
    for &k in cells {
        sx += (k % nx) as f64;
        sy += (k / nx) as f64;
    }
    let (mx, my) = (sx / n, sy / n);
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for &k in cells {
        let (x, y) = ((k % nx) as f64 - mx, (k / nx) as f64 - my);
        xx += x * x;
        yy += y * y;
        xy += x * y;
    }
    let (xx, yy, xy) = (xx / n, yy / n, xy / n);
    let tr = xx + yy;
    let disc = ((xx - yy) * (xx - yy) / 4.0 + xy * xy).sqrt();
    let (l1, l2) = (tr / 2.0 + disc, (tr / 2.0 - disc).max(0.0));
    // A uniform strip of length L has variance L²/12; one cell is added
    // (a single row of cells is one cell wide, not zero).
    let len = |v: f64| ((12.0 * v).sqrt() + 1.0) * d;
    (len(l1), len(l2))
}

/// For every cell: the share of `part` among the `all` cells within
/// `radius` cells (a square window), 0 where there are none.
fn share_map(spec: GridSpec, part: &[bool], all: &[bool], radius: usize) -> Vec<f32> {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let w = nx + 1;
    let mut sp = vec![0u32; w * (ny + 1)];
    let mut sa = vec![0u32; w * (ny + 1)];
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            let o = (j + 1) * w + i + 1;
            sp[o] = (part[k] && all[k]) as u32 + sp[o - 1] + sp[o - w] - sp[o - w - 1];
            sa[o] = all[k] as u32 + sa[o - 1] + sa[o - w] - sa[o - w - 1];
        }
    }
    let mut out = vec![0.0f32; nx * ny];
    for j in 0..ny {
        let (j0, j1) = (j.saturating_sub(radius), (j + radius + 1).min(ny));
        for i in 0..nx {
            let (i0, i1) = (i.saturating_sub(radius), (i + radius + 1).min(nx));
            let sum = |s: &[u32]| s[j1 * w + i1] + s[j0 * w + i0] - s[j0 * w + i1] - s[j1 * w + i0];
            let a = sum(&sa);
            if a > 0 {
                out[j * nx + i] = sum(&sp) as f32 / a as f32;
            }
        }
    }
    out
}

/// The cells of `inside` that a disc of `radius_m` cannot reach: what a
/// morphological opening removes.
pub fn thin(spec: GridSpec, inside: &[bool], radius_m: f32) -> Vec<bool> {
    let outside: Vec<bool> = inside.iter().map(|b| !b).collect();
    let depth = distance_to(spec, &outside);
    let core: Vec<bool> = depth.iter().map(|&d| d >= radius_m).collect();
    let from_core = distance_to(spec, &core);
    (0..inside.len()).map(|k| inside[k] && from_core[k] > radius_m).collect()
}

fn neighbours4(k: usize, nx: usize, ny: usize) -> impl Iterator<Item = usize> {
    let (i, j) = (k % nx, k / nx);
    [(i > 0).then(|| k - 1), (i + 1 < nx).then(|| k + 1), (j > 0).then(|| k - nx), (j + 1 < ny).then(|| k + nx)].into_iter().flatten()
}

/// Which water cells are open water: in a piece of at least
/// [`OPEN_WATER_CELLS`].
fn open_water(spec: GridSpec, water: &[bool]) -> Vec<bool> {
    let (_, comps) = components(spec, water);
    let mut open = vec![false; water.len()];
    for c in comps.iter().filter(|c| c.len() >= OPEN_WATER_CELLS) {
        for &k in c {
            open[k] = true;
        }
    }
    open
}

/// Take man-made shore works out of a water mask (true = water). `cover`
/// are the WorldCover codes, `wbm` the DEM water body mask (3 = river) when
/// there is one, `height` the ground in any datum (used only for reclaimed
/// land). See the module docs.
pub fn naturalize(spec: GridSpec, water: &mut [bool], cover: &[u8], wbm: Option<&[u8]>, height: &[f32], mode: CoastMode) -> CoastReport {
    let n = water.len();
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let cell_m2 = spec.spacing_m * spec.spacing_m;
    let mut rep = CoastReport { removed: vec![false; n], filled: vec![false; n], ..Default::default() };
    let built: Vec<bool> = cover.iter().map(|&c| c == land_cover::BUILT_UP).collect();
    // WI_DEBUG_COAST=1 prints every candidate and why it was kept or not.
    let debug = std::env::var_os("WI_DEBUG_COAST").is_some();
    // A disc leaves a sliver in every square corner (0.21 r²): pieces
    // under three times that are corners, not piers or basins.
    let sliver = |radius: f32| (0.65 * radius * radius / cell_m2 as f32) as usize;
    let on_edge = |k: usize| {
        let (i, j) = (k % nx, k / nx);
        i == 0 || j == 0 || i + 1 == nx || j + 1 == ny
    };
    if mode != CoastMode::Keep {
        // 1-2. Thin built land in open water, at two widths.
        for (radius, strip) in [(50.0f32, false), (260.0, true)] {
            let land: Vec<bool> = water.iter().map(|w| !w).collect();
            let open = open_water(spec, water);
            if !open.iter().any(|&o| o) {
                break;
            }
            let thin_land = thin(spec, &land, radius);
            let built_near = share_map(spec, &built, &land, 15);
            let thick_land: Vec<bool> = (0..n).map(|k| land[k] && !thin_land[k]).collect();
            let built_root = share_map(spec, &built, &thick_land, 30);
            let (_, comps) = components(spec, &thin_land);
            for comp in comps {
                if comp.len() < 3 || !comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| open[m])) {
                    continue;
                }
                let (len, wid) = shape(spec, &comp);
                let aspect = len / wid.max(spec.spacing_m);
                let nc = comp.len() as f32;
                let share = |f: &dyn Fn(u8) -> bool| comp.iter().filter(|&&k| f(cover[k])).count() as f32 / nc;
                let s_built = share(&|c| c == land_cover::BUILT_UP);
                let s_bare = share(&|c| c == land_cover::BARE);
                let s_woody = share(&|c| matches!(c, land_cover::TREES | land_cover::SHRUBLAND | land_cover::WETLAND | land_cover::MANGROVES));
                let s_veg = s_woody + share(&|c| matches!(c, land_cover::GRASSLAND | land_cover::CROPLAND | land_cover::MOSS_LICHEN));
                let around = comp.iter().map(|&k| built_near[k]).sum::<f32>() / nc;
                // An island: no thick land beside it.
                let island = !comp.iter().any(|&k| neighbours4(k, nx, ny).any(|m| land[m] && !thin_land[m]));
                // The built-up share of the solid land it is attached to.
                let root = comp.iter().map(|&k| built_root[k]).fold(0.0, f32::max);
                // How ruler-straight its sides are.
                let edge: Vec<usize> = comp.iter().copied().filter(|&k| neighbours4(k, nx, ny).any(|m| water[m])).collect();
                let straight = straight_runs(spec, &edge, 3.0).into_iter().fold(0.0, f32::max) as f64;
                let ruled = straight >= 0.5 * len;
                let artificial = if strip {
                    len >= 800.0 && aspect >= 3.0 && s_woody < 0.25 && straight >= 500.0 && straight >= 0.25 * len && (s_built >= 0.3 || root >= 0.5)
                } else if len < 80.0 || comp.len() < sliver(radius) {
                    // The corner a disc cannot reach, or a rock.
                    false
                } else if island {
                    // A detached breakwater, or a built platform.
                    s_built >= 0.7 || (aspect >= 6.0 && s_veg < 0.3 && ruled)
                } else {
                    s_built >= 0.5 || (aspect >= 3.0 && s_veg < 0.5 && (around >= 0.3 || root >= 0.5 || (aspect >= 8.0 && s_built + s_bare >= 0.6 && s_veg < 0.2 && ruled)))
                };
                if debug {
                    let (x, y) = spec.pos((comp[0] % nx) as u32, (comp[0] / nx) as u32);
                    eprintln!(
                        "coast: thin land r{radius:.0} at ({x:.0}, {y:.0}): {} cells, {len:.0} x {wid:.0} m, straight {straight:.0} m, built {s_built:.2} bare {s_bare:.2} woody {s_woody:.2} veg {s_veg:.2}, around {around:.2}, root {root:.2}, island {island} -> {}",
                        comp.len(),
                        if artificial { "removed" } else { "kept" }
                    );
                }
                if !artificial {
                    continue;
                }
                for &k in &comp {
                    water[k] = true;
                    rep.removed[k] = true;
                }
                if strip {
                    rep.strips += 1;
                    rep.strips_m2 += comp.len() as f64 * cell_m2;
                } else {
                    rep.works += 1;
                    rep.works_m2 += comp.len() as f64 * cell_m2;
                }
            }
        }
        // What a removed pier leaves standing alone in the water (its head,
        // a dolphin): islets under 3 ha within 150 m of removed cells, not
        // vegetated.
        if rep.removed.iter().any(|&r| r) {
            let land: Vec<bool> = water.iter().map(|w| !w).collect();
            let near_removed = distance_to(spec, &rep.removed);
            let (_, comps) = components(spec, &land);
            for comp in comps.iter().filter(|c| c.len() < 300) {
                let veg = comp.iter().filter(|&&k| !matches!(cover[k], land_cover::BUILT_UP | land_cover::BARE | land_cover::WATER)).count();
                if veg * 2 < comp.len() && comp.iter().any(|&k| near_removed[k] <= 150.0) {
                    for &k in comp {
                        water[k] = true;
                        rep.removed[k] = true;
                    }
                    rep.works_m2 += comp.len() as f64 * cell_m2;
                }
            }
        }
        // 3. Thin dead-end water in built-up land, at two widths.
        for (radius, max_len) in [(50.0f32, 1200.0f64), (150.0, 2000.0)] {
            let land: Vec<bool> = water.iter().map(|w| !w).collect();
            let open = open_water(spec, water);
            let thin_water = thin(spec, water, radius);
            let built_bank = share_map(spec, &built, &land, 8);
            let (_, comps) = components(spec, &thin_water);
            for comp in comps {
                if comp.len() < sliver(radius) || comp.iter().any(|&k| on_edge(k)) || !open[comp[0]] {
                    continue;
                }
                // Where it meets wider water: one place only (a dead end).
                let mut mouth: Vec<usize> = comp.iter().flat_map(|&k| neighbours4(k, nx, ny)).filter(|&m| water[m] && !thin_water[m]).collect();
                mouth.sort_unstable();
                mouth.dedup();
                if mouth.is_empty() || mouth.len() > 400 {
                    continue;
                }
                let mut group = vec![usize::MAX; mouth.len()];
                let mut groups = 0;
                for a in 0..mouth.len() {
                    if group[a] != usize::MAX {
                        continue;
                    }
                    group[a] = groups;
                    let mut stack = vec![a];
                    while let Some(p) = stack.pop() {
                        let (pi, pj) = ((mouth[p] % nx) as i64, (mouth[p] / nx) as i64);
                        for (q, g) in group.iter_mut().enumerate() {
                            if *g == usize::MAX && ((mouth[q] % nx) as i64 - pi).abs() <= 3 && ((mouth[q] / nx) as i64 - pj).abs() <= 3 {
                                *g = groups;
                                stack.push(q);
                            }
                        }
                    }
                    groups += 1;
                }
                let (len, _) = shape(spec, &comp);
                let banks = comp.iter().map(|&k| built_bank[k]).sum::<f32>() / comp.len() as f32;
                let river = wbm.is_some_and(|w| comp.iter().filter(|&&k| w[k] == 3).count() * 2 > comp.len());
                let fill = groups == 1 && len <= max_len && banks >= 0.6 && !river;
                if debug {
                    let (x, y) = spec.pos((comp[0] % nx) as u32, (comp[0] / nx) as u32);
                    eprintln!(
                        "coast: thin water r{radius:.0} at ({x:.0}, {y:.0}): {} cells, {len:.0} m long, {groups} mouths, built banks {banks:.2}, river {river} -> {}",
                        comp.len(),
                        if fill { "filled" } else { "kept" }
                    );
                }
                if !fill {
                    continue;
                }
                for &k in &comp {
                    water[k] = false;
                    rep.filled[k] = true;
                    rep.removed[k] = false;
                }
                rep.basins += 1;
                rep.basins_m2 += comp.len() as f64 * cell_m2;
            }
        }
    }
    // Straight shore beside built-up land: quay walls.
    let open = open_water(spec, water);
    let quay: Vec<usize> = (0..n).filter(|&k| !water[k] && matches!(cover[k], land_cover::BUILT_UP | land_cover::BARE) && neighbours4(k, nx, ny).any(|m| open[m])).collect();
    let land: Vec<bool> = water.iter().map(|w| !w).collect();
    let built_near = share_map(spec, &built, &land, 10);
    let quay: Vec<usize> = quay.into_iter().filter(|&k| built_near[k] >= 0.4).collect();
    let runs = straight_runs(spec, &quay, 2.0);
    let straight: Vec<usize> = quay.iter().zip(&runs).filter(|(_, &r)| r >= 300.0).map(|(&k, _)| k).collect();
    if mode == CoastMode::RemoveReclaimed && !straight.is_empty() {
        // 4. Low built-up ground behind those straight shores.
        let sea: Vec<f32> = (0..n).filter(|&k| open[k]).map(|k| height[k]).collect();
        let level = median(&sea);
        let mut from = vec![false; n];
        for &k in &straight {
            from[k] = true;
        }
        let dist = distance_to(spec, &from);
        let mut queue: std::collections::VecDeque<usize> = straight.iter().copied().collect();
        let mut taken = vec![false; n];
        for &k in &straight {
            taken[k] = true;
        }
        while let Some(k) = queue.pop_front() {
            for m in neighbours4(k, nx, ny) {
                if !taken[m] && !water[m] && dist[m] <= 600.0 && height[m] <= level + 3.5 && matches!(cover[m], land_cover::BUILT_UP | land_cover::BARE) {
                    taken[m] = true;
                    queue.push_back(m);
                }
            }
        }
        for k in 0..n {
            if taken[k] {
                water[k] = true;
                rep.removed[k] = true;
                rep.filled[k] = false;
                rep.reclaimed_m2 += cell_m2;
            }
        }
    } else {
        rep.straight_quay_m = straight.len() as f64 * spec.spacing_m;
    }
    rep
}

/// Give filled water a ground: every `filled` cell becomes the average of
/// its neighbours, solved to rest (a membrane stretched between the land
/// around the basin and `shore_m` where it meets water), so the fill has
/// no step and no pit.
pub fn blend_filled(spec: GridSpec, filled: &[bool], water: &[bool], height: &mut [f32], shore_m: f32) {
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let cells: Vec<usize> = (0..filled.len()).filter(|&k| filled[k]).collect();
    if cells.is_empty() {
        return;
    }
    for &k in &cells {
        height[k] = shore_m;
    }
    for _ in 0..400 {
        let mut moved = 0.0f32;
        for &k in &cells {
            let (mut sum, mut cnt) = (0.0f32, 0.0f32);
            for m in neighbours4(k, nx, ny) {
                sum += if water[m] { shore_m } else { height[m] };
                cnt += 1.0;
            }
            // Over-relaxed (1.6) so wide basins settle in time.
            let v = height[k] + 1.6 * (sum / cnt - height[k]);
            moved = moved.max((v - height[k]).abs());
            height[k] = v;
        }
        if moved < 0.01 {
            break;
        }
    }
    for &k in &cells {
        height[k] = height[k].max(shore_m);
    }
}

/// For each of `cells` (indices into the grid): the length in metres of
/// the longest straight run of those cells it lies on. A run is a row of
/// cells within about 15 m of one line with no gap over 30 m. Directions
/// are tried every `step_deg` degrees.
pub fn straight_runs(spec: GridSpec, cells: &[usize], step_deg: f64) -> Vec<f32> {
    let nx = spec.nx as usize;
    let d = spec.spacing_m;
    let mut best = vec![0.0f32; cells.len()];
    if cells.len() < 3 {
        return best;
    }
    let pos: Vec<(f64, f64)> = cells.iter().map(|&k| ((k % nx) as f64 * d, (k / nx) as f64 * d)).collect();
    let mut items: Vec<(i64, f64, u32)> = Vec::with_capacity(cells.len());
    let steps = (180.0 / step_deg).round() as usize;
    for a in 0..steps {
        let th = (a as f64 * step_deg).to_radians();
        let (s, c) = th.sin_cos();
        for shift in [0.0, 7.5] {
            items.clear();
            items.extend(pos.iter().enumerate().map(|(q, &(x, y))| ((((y * c - x * s) + shift) / 15.0).floor() as i64, x * c + y * s, q as u32)));
            items.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
            let mut start = 0;
            for e in 1..=items.len() {
                let brk = e == items.len() || items[e].0 != items[e - 1].0 || items[e].1 - items[e - 1].1 > 30.0;
                if brk {
                    let len = (items[e - 1].1 - items[start].1 + d) as f32;
                    if e - start >= 3 {
                        for it in &items[start..e] {
                            let b = &mut best[it.2 as usize];
                            if len > *b {
                                *b = len;
                            }
                        }
                    }
                    start = e;
                }
            }
        }
    }
    best
}

/// The longest ruler-straight stretch of a site's shore (sea and lakes of
/// 1 km² or more), metres. A natural coast gives a few hundred metres; a
/// quay or a breakwater a kilometre or more.
pub fn longest_straight_run(site: &Site) -> f32 {
    let spec = site.height.spec;
    let (nx, ny) = (spec.nx as usize, spec.ny as usize);
    let water: Vec<bool> = site.water.data.iter().map(|&w| w != WaterKind::Land as u8).collect();
    let open = open_water(spec, &water);
    let shore: Vec<usize> = (0..water.len())
        .filter(|&k| {
            let (i, j) = (k % nx, k / nx);
            !water[k] && i > 0 && j > 0 && i + 1 < nx && j + 1 < ny && neighbours4(k, nx, ny).any(|m| open[m])
        })
        .collect();
    straight_runs(spec, &shore, 1.0).into_iter().fold(0.0, f32::max)
}

/// Land and water that differ between two sites of the same area:
/// (land in `a` that is water in `b`, water in `a` that is land in `b`), m².
pub fn changed_area(a: &Site, b: &Site) -> (f64, f64) {
    let cell = a.height.spec.spacing_m * a.height.spec.spacing_m;
    let land = WaterKind::Land as u8;
    let (mut to_water, mut to_land) = (0usize, 0usize);
    for (&x, &y) in a.water.data.iter().zip(&b.water.data) {
        to_water += (x == land && y != land) as usize;
        to_land += (x != land && y == land) as usize;
    }
    (to_water as f64 * cell, to_land as f64 * cell)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight coast along y = 0 (sea to the south), 3 km square.
    struct World {
        spec: GridSpec,
        water: Vec<bool>,
        cover: Vec<u8>,
    }

    fn world(cover: u8) -> World {
        let spec = GridSpec::centered(3000.0, 10.0);
        let n = spec.len();
        let mut w = World { spec, water: vec![false; n], cover: vec![cover; n] };
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (_, y) = spec.pos(i, j);
                w.water[spec.index(i, j)] = y < 0.0;
            }
        }
        w
    }

    impl World {
        fn rect(&mut self, x0: f64, x1: f64, y0: f64, y1: f64, water: bool, cover: u8) {
            for j in 0..self.spec.ny {
                for i in 0..self.spec.nx {
                    let (x, y) = self.spec.pos(i, j);
                    if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                        let k = self.spec.index(i, j);
                        self.water[k] = water;
                        self.cover[k] = cover;
                    }
                }
            }
        }
        fn at(&self, x: f64, y: f64) -> bool {
            let i = ((x - self.spec.origin_x) / self.spec.spacing_m).round() as u32;
            let j = ((y - self.spec.origin_y) / self.spec.spacing_m).round() as u32;
            self.water[self.spec.index(i, j)]
        }
        fn run(&mut self, mode: CoastMode) -> CoastReport {
            let h = vec![2.0f32; self.water.len()];
            naturalize(self.spec, &mut self.water, &self.cover, None, &h, mode)
        }
    }

    #[test]
    fn piers_and_basins_go_natural_spits_and_islands_stay() {
        let mut w = world(land_cover::BUILT_UP);
        // A pier (40 m x 400 m), a slip (60 m x 300 m) and a detached
        // breakwater (30 m x 700 m) off a built-up shore.
        w.rect(-900.0, -860.0, -400.0, 0.0, false, land_cover::BUILT_UP);
        w.rect(-500.0, -440.0, 0.0, 300.0, true, land_cover::WATER);
        w.rect(-200.0, 500.0, -830.0, -800.0, false, land_cover::BARE);
        // A natural shore to the east: grass, a wooded island (80 m), a
        // creek (40 m wide, to the map edge) between wooded banks.
        w.rect(700.0, 1500.0, 0.0, 1500.0, false, land_cover::GRASSLAND);
        w.rect(1000.0, 1080.0, -300.0, -220.0, false, land_cover::TREES);
        w.rect(1200.0, 1240.0, 0.0, 1500.0, true, land_cover::WATER);
        let before = w.water.clone();
        let rep = w.run(CoastMode::RemoveHarbourWorks);
        assert!(w.at(-880.0, -200.0), "the pier is water now");
        assert!(!w.at(-470.0, 150.0), "the slip is filled");
        assert!(w.at(150.0, -815.0), "the breakwater is gone");
        assert!(!w.at(1040.0, -260.0), "the wooded island stays");
        assert!(w.at(1220.0, 700.0), "the creek stays");
        assert_eq!((rep.works, rep.basins), (2, 1), "{}", rep.note(CoastMode::RemoveHarbourWorks));
        assert!(rep.works_m2 > 30_000.0 && rep.basins_m2 > 15_000.0);
        // The natural half (x > 700) is untouched, cell for cell.
        for (k, (was, is)) in before.iter().zip(&w.water).enumerate() {
            let (x, _) = w.spec.pos((k % w.spec.nx as usize) as u32, (k / w.spec.nx as usize) as u32);
            if x > 650.0 {
                assert_eq!(was, is);
            }
        }
        assert!(rep.note(CoastMode::RemoveHarbourWorks).contains("2 piers"));
    }

    #[test]
    fn keep_mode_changes_nothing() {
        let mut w = world(land_cover::BUILT_UP);
        w.rect(-900.0, -860.0, -400.0, 0.0, false, land_cover::BUILT_UP);
        let before = w.water.clone();
        let rep = w.run(CoastMode::Keep);
        assert_eq!(before, w.water);
        assert!(!rep.changed() && rep.note(CoastMode::Keep).contains("kept"));
        // The straight quay is flagged.
        assert!(rep.straight_quay_m > 1000.0, "{}", rep.straight_quay_m);
    }

    #[test]
    fn a_runway_into_the_sea_goes_a_wooded_peninsula_stays() {
        let mut w = world(land_cover::BUILT_UP);
        // 250 m x 1200 m of grass and tarmac off a built-up shore.
        w.rect(-600.0, -350.0, -1200.0, 0.0, false, land_cover::GRASSLAND);
        w.rect(-500.0, -450.0, -1200.0, 0.0, false, land_cover::BUILT_UP);
        // The same shape, wooded, off a wooded shore.
        w.rect(300.0, 1500.0, 0.0, 1500.0, false, land_cover::TREES);
        w.rect(700.0, 950.0, -1200.0, 0.0, false, land_cover::TREES);
        let rep = w.run(CoastMode::RemoveHarbourWorks);
        assert!(w.at(-470.0, -700.0), "the runway is water now");
        assert!(!w.at(820.0, -700.0), "the wooded peninsula stays");
        assert_eq!(rep.strips, 1);
        assert!(rep.strips_m2 > 250_000.0);
    }

    #[test]
    fn reclaimed_land_only_when_asked() {
        let mut a = world(land_cover::BUILT_UP);
        let rep = a.run(CoastMode::RemoveHarbourWorks);
        assert_eq!(rep.reclaimed_m2, 0.0);
        assert!(!a.at(0.0, 300.0));
        let mut b = world(land_cover::BUILT_UP);
        let rep = b.run(CoastMode::RemoveReclaimed);
        // Low built-up ground behind the straight shore, out to 600 m.
        assert!(b.at(0.0, 300.0) && !b.at(0.0, 900.0));
        assert!(rep.reclaimed_m2 > 1.0e6, "{}", rep.reclaimed_m2);
    }

    #[test]
    fn straight_runs_measure_lines_not_curves() {
        let spec = GridSpec::centered(4000.0, 10.0);
        // A straight row of 150 cells at a slant, and a circle.
        let line: Vec<usize> = (0..150).map(|q| spec.index(50 + q, 60 + q / 3)).collect();
        let r = straight_runs(spec, &line, 1.0);
        let longest = r.iter().cloned().fold(0.0, f32::max);
        assert!(longest > 1400.0 && longest < 1700.0, "{longest}");
        let circle: Vec<usize> = (0..720)
            .map(|q| {
                let a = q as f64 * std::f64::consts::TAU / 720.0;
                spec.index((200.0 + 60.0 * a.cos()).round() as u32, (200.0 + 60.0 * a.sin()).round() as u32)
            })
            .collect();
        let longest = straight_runs(spec, &circle, 1.0).into_iter().fold(0.0, f32::max);
        assert!(longest < 400.0, "{longest}");
    }
}
