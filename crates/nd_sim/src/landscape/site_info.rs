//! [r25-site] What the New Game screen shows of a real site before a city
//! is started on it: a summary (size, climate, land cover, credits), a
//! picture (relief, water, trees), and the playability checks of a start
//! square at an offset. Everything is read from the site file through
//! `wi_site`; nothing here changes a landscape.
//!
//! [r25-site2] The water shown and checked is the game's own: one
//! derivation ([`SiteWater::of`], the function the landscape is made by),
//! run once per site opened and handed to the `_with` functions (a drag of
//! the start square re-runs only the checks). The plain functions derive
//! it themselves each call.

use super::site::{LandClass, SiteWater, SITE_KEEP_LEVEL};
use super::*;

/// The least dry land a start square needs (plan: about 30%).
pub const MIN_DRY_SHARE: f32 = 0.30;
/// How far from the start's centre the ways to elsewhere end at the start.
const START_REACH: f32 = WAY_REACH;
/// The longest water a way may bridge (as `world/site_ways.rs`).
const MAX_BRIDGE: f32 = 1500.0;

/// One source's credit, to be shown as written.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteCredit {
    pub name: String,
    pub version: String,
    pub licence: String,
    /// The attribution text: shown verbatim.
    pub line: String,
    pub url: String,
}

/// What a site is, for the New Game screen.
#[derive(Clone, Debug)]
pub struct SiteSummary {
    /// Coordinates ("33.792°N 118.380°W"): never a place name.
    pub label: String,
    pub size_m: f32,
    /// How far the far land reaches from the site's centre.
    pub far_radius_m: f32,
    pub generator: String,
    pub fingerprint: String,
    pub koppen: String,
    /// The Köppen class in plain words.
    pub koppen_name: &'static str,
    /// The look the game gives it.
    pub game_climate: Climate,
    /// Share of the site that is dry land (game water taken off).
    pub land_share: f32,
    /// Land cover of the dry land, largest first (shares of the dry land).
    pub cover: Vec<(LandClass, f32)>,
    /// Mean tree cover of the dry land, 0..1.
    pub tree_cover: f32,
    /// Lowest and highest dry ground, metres.
    pub height_range: (f32, f32),
    /// Lakes kept as water, lakes dropped (too high above the sea).
    pub lakes: (usize, usize),
    /// Rivers in the file, and how many of them are seasonal dry washes.
    pub rivers: (usize, usize),
    /// The start square's centre may be this far east or north of the
    /// site's centre at most.
    pub room_m: f32,
    /// The farthest ring of tiles the site holds from its centre.
    pub rings: i32,
    pub climate_lines: Vec<String>,
    pub credits: Vec<SiteCredit>,
    pub notes: Vec<String>,
}

/// The checks of a start square.
#[derive(Clone, Debug, PartialEq)]
pub struct StartChecks {
    /// The offset as the game will use it (whole 10 m cells, inside the room).
    pub offset: [f32; 2],
    /// The 3.6 km square lies inside the site.
    pub fits: bool,
    /// Share of the start square that is dry land.
    pub dry_share: f32,
    /// The centre and the ground 200 m round it are dry.
    pub dry_centre: bool,
    /// Sides of the map (of 4) that can be reached by land from the centre,
    /// bridging water up to 1.5 km: the highway and the railway need two.
    pub sides_by_land: u8,
    /// Open sea within reach of the start (ships, a port).
    pub sea: bool,
    /// Lowest and highest dry ground in the start square, metres.
    pub height_range: (f32, f32),
    /// Share of the square's dry ground steeper than 1 in 5.
    pub steep_share: f32,
    /// Why a city cannot be started here.
    pub problems: Vec<String>,
    /// What to know before starting.
    pub warnings: Vec<String>,
}

impl StartChecks {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// The game's climate for a place's normals: its Köppen group, and Arctic
/// for any place whose year averages below freezing.
pub fn game_climate(c: &wi_site::Climate) -> Climate {
    let mean = c.t_mean_c.iter().sum::<f32>() / 12.0;
    match c.koppen_code.as_bytes() {
        [b'E', ..] | [b'D', _, b'c' | b'd', ..] => Climate::Arctic,
        _ if mean < -1.0 => Climate::Arctic,
        [b'A', ..] => Climate::Tropical,
        [b'B', ..] => Climate::Desert,
        _ => Climate::Temperate,
    }
}

/// A Köppen-Geiger code in plain words.
pub fn koppen_name(code: &str) -> &'static str {
    match code {
        "Af" => "tropical rainforest",
        "Am" => "tropical monsoon",
        "Aw" => "tropical savanna",
        "BWh" => "hot desert",
        "BWk" => "cold desert",
        "BSh" => "hot steppe",
        "BSk" => "cold steppe",
        "Csa" => "Mediterranean, hot dry summer",
        "Csb" => "Mediterranean, warm dry summer",
        "Csc" => "Mediterranean, cool dry summer",
        "Cwa" => "humid subtropical, dry winter",
        "Cwb" => "subtropical highland, dry winter",
        "Cwc" => "cold subtropical highland, dry winter",
        "Cfa" => "humid subtropical",
        "Cfb" => "oceanic",
        "Cfc" => "subpolar oceanic",
        "Dsa" | "Dsb" => "continental, dry summer",
        "Dsc" | "Dsd" => "subarctic, dry summer",
        "Dwa" | "Dwb" => "continental, dry winter",
        "Dwc" | "Dwd" => "subarctic, dry winter",
        "Dfa" => "humid continental, hot summer",
        "Dfb" => "humid continental, warm summer",
        "Dfc" | "Dfd" => "subarctic",
        "ET" => "tundra",
        "EF" => "ice cap",
        _ => "unclassified",
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn arg_max(m: &[f32; 12]) -> usize {
    (0..12).fold(0, |b, k| if m[k] > m[b] { k } else { b })
}

fn arg_min(m: &[f32; 12]) -> usize {
    (0..12).fold(0, |b, k| if m[k] < m[b] { k } else { b })
}

/// The climate in a few lines: the place's normals, then what the game
/// makes of them.
pub fn climate_lines(c: &wi_site::Climate) -> Vec<String> {
    let mean = |m: &[f32; 12]| m.iter().sum::<f32>() / 12.0;
    let (hot, cold) = (arg_max(&c.t_max_c), arg_min(&c.t_min_c));
    let (wet, dry) = (arg_max(&c.precip_mm), arg_min(&c.precip_mm));
    let snowy: Vec<&str> = (0..12).filter(|&k| c.snow_swe_mm[k] >= 5.0).map(|k| MONTHS[k]).collect();
    let game = game_climate(c);
    let p = crate::weather::site_profile(c, game, 0.0);
    vec![
        format!("Köppen {}: {} (normals {})", c.koppen_code, koppen_name(&c.koppen_code), c.period),
        format!("Temperature: {:.1} °C over the year; {} days reach {:.0} °C, {} nights fall to {:.0} °C", mean(&c.t_mean_c), MONTHS[hot], c.t_max_c[hot], MONTHS[cold], c.t_min_c[cold]),
        format!("Rain: {:.0} mm a year; wettest {} ({:.0} mm), driest {} ({:.0} mm)", c.precip_mm.iter().sum::<f32>(), MONTHS[wet], c.precip_mm[wet], MONTHS[dry], c.precip_mm[dry]),
        if snowy.is_empty() { "Snow: none lies".to_string() } else { format!("Snow lies in {}", snowy.join(", ")) },
        format!("Wind: {:.1} m/s at 10 m; sun: {:.1} hours a day, {:.0} W/m²", mean(&c.wind_ms), mean(&c.sunshine_h), mean(&c.solar_wm2)),
        format!(
            "In the game: the {} look; {:.0} °C mean, days {:.0} °C either side; sky {:.0}% cloud; wind {:.1} m/s at turbine height; sun {:.0}% of a desert's (yearly means: the game has no seasons yet)",
            game.label(),
            p.mean_temp_c,
            p.daily_swing_c,
            p.cloud * 100.0,
            p.mean_wind_ms,
            p.sun * 100.0
        ),
    ]
}

/// The credits of a site file's header (cheap: no grid is decoded).
pub fn credits_of(bytes: &[u8]) -> Vec<SiteCredit> {
    wi_site::parse_header(bytes).map(|h| h.0.credits.iter().map(credit).collect()).unwrap_or_default()
}

fn credit(c: &wi_site::Credit) -> SiteCredit {
    SiteCredit { name: c.name.clone(), version: c.version.clone(), licence: c.licence.clone(), line: c.line.clone(), url: c.url.clone() }
}

impl SiteGround {
    /// [r25-site] The data credits of the site this city stands on, to be
    /// shown verbatim.
    pub fn credits(&self) -> Vec<SiteCredit> {
        credits_of(self.file_bytes())
    }
}

fn is_sea_kind(w: u8) -> bool {
    w == wi_site::WaterKind::Sea as u8 || w == wi_site::WaterKind::Tidal as u8
}

/// The site's side in metres and nodes, if its grid is one the game takes.
fn square(site: &wi_site::Site) -> Result<(f32, usize), String> {
    let s = site.height.spec;
    if s.nx != s.ny || (s.spacing_m - CELL as f64).abs() > 1e-6 || s.nx < 2 {
        return Err(format!("the site's height grid is {} x {} at {} m: the game needs a square 10 m grid", s.nx, s.ny, s.spacing_m));
    }
    Ok(((s.nx - 1) as f32 * CELL, s.nx as usize))
}

/// The summary of a site file's content.
pub fn summary(site: &wi_site::Site, fingerprint: &str) -> Result<SiteSummary, String> {
    summary_with(site, &SiteWater::of(site), fingerprint)
}

/// [`summary`] with the site's water already derived.
pub fn summary_with(site: &wi_site::Site, water: &SiteWater, fingerprint: &str) -> Result<SiteSummary, String> {
    let (size, n) = square(site)?;
    let total = n * n;
    let mut counts = [0usize; 12];
    let (mut dry, mut trees, mut lo, mut hi) = (0usize, 0.0f64, f32::MAX, f32::MIN);
    for k in 0..total {
        if water.wet(k) {
            continue;
        }
        dry += 1;
        counts[LandClass::from_code(site.land_cover.data[k]) as usize] += 1;
        trees += site.tree_cover.data[k] as f64;
        let h = site.height.data[k];
        lo = lo.min(h);
        hi = hi.max(h);
    }
    let mut cover: Vec<(LandClass, f32)> = LandClass::ALL.iter().map(|&c| (c, counts[c as usize] as f32 / dry.max(1) as f32)).filter(|c| c.1 >= 0.005).collect();
    cover.sort_by(|a, b| b.1.total_cmp(&a.1));
    let kept = site.lakes.iter().filter(|l| l.level_m <= SITE_KEEP_LEVEL).count();
    let room = (size * 0.5 - LAND_HALF).max(0.0);
    Ok(SiteSummary {
        label: site.area.label(),
        size_m: size,
        far_radius_m: site.far.as_ref().map_or(0.0, |_| site.area.far_radius_m as f32),
        generator: site.generator.clone(),
        fingerprint: fingerprint.to_string(),
        koppen: site.climate.koppen_code.clone(),
        koppen_name: koppen_name(&site.climate.koppen_code),
        game_climate: game_climate(&site.climate),
        land_share: dry as f32 / total as f32,
        cover,
        tree_cover: if dry > 0 { (trees / dry as f64 / 100.0) as f32 } else { 0.0 },
        height_range: if dry > 0 { (lo, hi) } else { (0.0, 0.0) },
        lakes: (kept, site.lakes.len() - kept),
        rivers: (site.rivers.len(), site.rivers.iter().filter(|r| r.seasonal).count()),
        room_m: room,
        rings: START_RING + (room / TILE + 1e-3).floor() as i32,
        climate_lines: climate_lines(&site.climate),
        credits: site.credits.iter().map(credit).collect(),
        notes: site.notes.clone(),
    })
}

/// The start square's offset as the game takes it: whole cells, held
/// inside the room the site leaves.
pub fn snap_offset(site: &wi_site::Site, offset: [f32; 2]) -> [f32; 2] {
    let room = square(site).map_or(0.0, |(size, _)| (size * 0.5 - LAND_HALF).max(0.0));
    let room = (room / CELL).floor() * CELL;
    // [r25-site2] Not a number: the site's centre.
    let snap = |v: f32| if v.is_finite() { ((v / CELL).round() * CELL).clamp(-room, room) } else { 0.0 };
    [snap(offset[0]), snap(offset[1])]
}

/// The playability checks of the 3.6 km start square whose centre is
/// `offset` metres east and north of the site's centre.
pub fn start_checks(site: &wi_site::Site, offset: [f32; 2]) -> StartChecks {
    start_checks_with(site, &SiteWater::of(site), offset)
}

/// [`start_checks`] with the site's water already derived.
pub fn start_checks_with(site: &wi_site::Site, water: &SiteWater, offset: [f32; 2]) -> StartChecks {
    // [r25-site2] Not a number: no square at all (and no panic).
    if !offset[0].is_finite() || !offset[1].is_finite() {
        let mut c = StartChecks { offset: [0.0, 0.0], fits: false, dry_share: 0.0, dry_centre: false, sides_by_land: 0, sea: false, height_range: (0.0, 0.0), steep_share: 0.0, problems: Vec::new(), warnings: Vec::new() };
        c.problems.push("the offset is not a number: give metres east and north of the site's centre".into());
        return c;
    }
    let mut c = StartChecks { offset, fits: false, dry_share: 0.0, dry_centre: false, sides_by_land: 0, sea: false, height_range: (0.0, 0.0), steep_share: 0.0, problems: Vec::new(), warnings: Vec::new() };
    let (size, n) = match square(site) {
        Ok(v) => v,
        Err(e) => {
            c.problems.push(e);
            return c;
        }
    };
    let half = size * 0.5;
    let room = half - LAND_HALF;
    if room < -0.5 {
        c.problems.push(format!("the site is {:.1} km across: the starting map needs 3.6 km", size / 1000.0));
        return c;
    }
    let snapped = [(offset[0] / CELL).round() * CELL, (offset[1] / CELL).round() * CELL];
    c.offset = snapped;
    c.fits = snapped[0].abs() <= room + 0.5 && snapped[1].abs() <= room + 0.5;
    if !c.fits {
        c.problems.push(format!("the 3.6 km starting map does not fit in the site there: its centre may be at most {:.0} m east or north of the site's centre", room.max(0.0)));
        return c;
    }
    // Site node of a point (east, north of the site's centre), if inside.
    let node = |e: f32, nn: f32| -> Option<usize> {
        let (i, j) = (((e + half) / CELL).round(), ((nn + half) / CELL).round());
        (i >= 0.0 && j >= 0.0 && (i as usize) < n && (j as usize) < n).then(|| j as usize * n + i as usize)
    };
    // The far grids past the site's square.
    let far_wet = |e: f32, nn: f32| -> Option<(bool, bool)> {
        let f = site.far.as_ref()?;
        let s = f.water.spec;
        let (i, j) = (((e as f64 - s.origin_x) / s.spacing_m).round(), ((nn as f64 - s.origin_y) / s.spacing_m).round());
        if i < 0.0 || j < 0.0 || i as u32 >= s.nx || j as u32 >= s.ny {
            return None;
        }
        let w = f.water.get(i as u32, j as u32);
        let wet = is_sea_kind(w) || (w != wi_site::WaterKind::Land as u8 && f.height.get(i as u32, j as u32) <= SITE_KEEP_LEVEL);
        Some((wet, is_sea_kind(w)))
    };
    // (wet, open sea) at a point; past all data: dry land.
    let wet_at = |e: f32, nn: f32| -> (bool, bool) {
        match node(e, nn) {
            Some(k) => (water.wet(k), water.kind.get(k) == Some(&SiteWater::SEA)),
            None => far_wet(e, nn).unwrap_or((false, false)),
        }
    };
    // [r25-site2] Water that refuses a centre on it: all but a stream up
    // to 12 m wide (the street grid bridges that).
    let blocks = |e: f32, nn: f32| -> bool {
        match node(e, nn) {
            Some(k) => water.blocks_centre(k),
            None => far_wet(e, nn).is_some_and(|w| w.0),
        }
    };
    let (ox, oy) = (snapped[0], snapped[1]);

    // The start square: dry share, heights, steep ground (every 3rd node).
    let (mut all, mut dry, mut steep, mut lo, mut hi) = (0usize, 0usize, 0usize, f32::MAX, f32::MIN);
    let step = 3;
    let cells = (LAND_HALF * 2.0 / CELL) as i32;
    for j in (0..=cells).step_by(step) {
        for i in (0..=cells).step_by(step) {
            let (e, nn) = (ox - LAND_HALF + i as f32 * CELL, oy - LAND_HALF + j as f32 * CELL);
            let Some(k) = node(e, nn) else { continue };
            all += 1;
            if water.wet(k) {
                continue;
            }
            dry += 1;
            let h = site.height.data[k];
            lo = lo.min(h);
            hi = hi.max(h);
            let at = |di: i32, dj: i32| node(e + di as f32 * CELL, nn + dj as f32 * CELL).map_or(h, |q| site.height.data[q]);
            let (gx, gy) = ((at(1, 0) - at(-1, 0)) / (2.0 * CELL), (at(0, 1) - at(0, -1)) / (2.0 * CELL));
            if (gx * gx + gy * gy).sqrt() > 0.2 {
                steep += 1;
            }
        }
    }
    c.dry_share = dry as f32 / all.max(1) as f32;
    c.height_range = if dry > 0 { (lo, hi) } else { (0.0, 0.0) };
    c.steep_share = steep as f32 / dry.max(1) as f32;
    c.dry_centre = !blocks(ox, oy) && (0..8).all(|k| {
        let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * 200.0;
        !blocks(ox + d.x, oy + d.y)
    });
    if c.dry_centre && wet_at(ox, oy).0 {
        c.warnings.push("a stream runs through the middle of the starting map: the first streets bridge it".into());
    }

    // By land to the sides: a flood from the centre over a coarse grid out
    // to where the ways end, bridging water up to MAX_BRIDGE in one go.
    let g = 120.0f32;
    let m = (2.0 * START_REACH / g).round() as usize + 1;
    let at = |k: usize| (ox - START_REACH + (k % m) as f32 * g, oy - START_REACH + (k / m) as f32 * g);
    let wet: Vec<(bool, bool)> = (0..m * m).map(|k| wet_at(at(k).0, at(k).1)).collect();
    c.sea = wet.iter().any(|w| w.1);
    let max_run = (MAX_BRIDGE / g) as u16;
    let mut run = vec![u16::MAX; m * m];
    let src = (m / 2) * m + m / 2;
    run[src] = 0;
    let mut queue = std::collections::VecDeque::from([src]);
    while let Some(k) = queue.pop_front() {
        let (i, j) = (k % m, k / m);
        for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (x, y) = (i as i32 + di, j as i32 + dj);
            if x < 0 || y < 0 || x as usize >= m || y as usize >= m {
                continue;
            }
            let q = y as usize * m + x as usize;
            let r = if wet[q].0 { run[k] + 1 } else { 0 };
            if r <= max_run && r < run[q] {
                run[q] = r;
                queue.push_back(q);
            }
        }
    }
    let side = |cells: &mut dyn Iterator<Item = usize>| {
        let mut hit = false;
        for k in cells {
            hit |= run[k] == 0;
        }
        hit as u8
    };
    c.sides_by_land = side(&mut (0..m)) + side(&mut ((m - 1) * m..m * m)) + side(&mut (0..m).map(|j| j * m)) + side(&mut (0..m).map(|j| j * m + m - 1));

    if !c.dry_centre {
        c.problems.push("the middle of the starting map is under water (or within 200 m of it): move the square onto dry land".into());
    }
    if c.dry_share < MIN_DRY_SHARE {
        c.problems.push(format!("only {:.0}% of the starting map is dry land: a city needs {:.0}% or more", c.dry_share * 100.0, MIN_DRY_SHARE * 100.0));
    }
    match c.sides_by_land {
        0 => c.warnings.push("an island: no way out by land, so no highway or railway is laid; people and goods come by sea and air".into()),
        1 => c.warnings.push("one way out by land (a headland): no highway or railway is laid yet for such a start".into()),
        _ => {}
    }
    if c.steep_share > 0.35 {
        c.warnings.push(format!("{:.0}% of the dry ground is steeper than 1 in 5: little level land to build on", c.steep_share * 100.0));
    }
    if hi - lo > 250.0 && dry > 0 {
        c.warnings.push(format!("the ground climbs {:.0} m across the starting map: roads and rail will be long and steep", hi - lo));
    }
    c
}

/// The start nearest `from` that passes the checks, with the most ways out
/// by land (searched on a 300 m grid of offsets); `None` when no square of
/// the site does.
pub fn best_start(site: &wi_site::Site, from: [f32; 2]) -> Option<[f32; 2]> {
    best_start_with(site, &SiteWater::of(site), from)
}

/// [`best_start`] with the site's water already derived.
pub fn best_start_with(site: &wi_site::Site, water: &SiteWater, from: [f32; 2]) -> Option<[f32; 2]> {
    if !from[0].is_finite() || !from[1].is_finite() {
        return None;
    }
    let here = start_checks_with(site, water, snap_offset(site, from));
    if here.ok() && here.sides_by_land >= 2 {
        return Some(here.offset);
    }
    let room = snap_offset(site, [f32::MAX, f32::MAX])[0];
    let steps = (room / 300.0).floor() as i32;
    let mut best: Option<(f32, [f32; 2])> = here.ok().then_some((1e9 - here.sides_by_land as f32 * 1e8, here.offset));
    for j in -steps..=steps {
        for i in -steps..=steps {
            let o = [i as f32 * 300.0, j as f32 * 300.0];
            let d = ((o[0] - from[0]).powi(2) + (o[1] - from[1]).powi(2)).sqrt();
            // Two ways out beats one beats none; then the nearest.
            if best.is_some_and(|b| b.0 <= d) {
                continue;
            }
            let c = start_checks_with(site, water, o);
            if c.ok() {
                let score = d + (2 - c.sides_by_land.min(2)) as f32 * 1e8;
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, c.offset));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// A picture of the site for the New Game screen: `px` by `px` pixels of
/// sRGB RGBA, north up and east right: the relief shaded from the
/// north-west, land coloured by its cover and darkened by its trees, the
/// water the game keeps in blue, water it drops (too high above the sea)
/// pale.
pub fn preview_rgba(site: &wi_site::Site, px: usize) -> Vec<u8> {
    preview_rgba_with(site, &SiteWater::of(site), px)
}

/// [`preview_rgba`] with the site's water already derived.
pub fn preview_rgba_with(site: &wi_site::Site, water: &SiteWater, px: usize) -> Vec<u8> {
    let n = site.height.spec.nx as usize;
    let ny = site.height.spec.ny as usize;
    let mut out = vec![255u8; px * px * 4];
    if n < 2 || ny < 2 || px < 2 {
        return out;
    }
    let h = |i: usize, j: usize| site.height.data[j.min(ny - 1) * n + i.min(n - 1)];
    // Shade strength: steeper sites need less exaggeration.
    for r in 0..px {
        // Row 0 is the north edge.
        let j = ((px - 1 - r) * (ny - 1)) / (px - 1);
        for col in 0..px {
            let i = (col * (n - 1)) / (px - 1);
            let k = j * n + i;
            let w = site.water.data[k];
            let rgb: [f32; 3] = if w != wi_site::WaterKind::Land as u8 || water.wet(k) {
                if water.wet(k) {
                    if water.kind.get(k) == Some(&SiteWater::SEA) {
                        let depth = (-site.height.data[k]).clamp(0.0, 30.0) / 30.0;
                        [0.22 - 0.10 * depth, 0.42 - 0.14 * depth, 0.62 - 0.14 * depth]
                    } else {
                        [0.26, 0.52, 0.70]
                    }
                } else {
                    // Water the game drops: a dry hollow or gully.
                    [0.66, 0.74, 0.78]
                }
            } else {
                let base: [f32; 3] = match LandClass::from_code(site.land_cover.data[k]) {
                    LandClass::Trees => [0.24, 0.40, 0.20],
                    LandClass::Shrub => [0.50, 0.52, 0.33],
                    LandClass::Grass | LandClass::Unknown | LandClass::Water => [0.54, 0.63, 0.36],
                    LandClass::Crops => [0.74, 0.70, 0.42],
                    LandClass::BuiltUp => [0.66, 0.63, 0.60],
                    LandClass::Bare => [0.72, 0.67, 0.58],
                    LandClass::Snow => [0.94, 0.95, 0.97],
                    LandClass::Wetland => [0.38, 0.54, 0.48],
                    LandClass::Mangrove => [0.20, 0.42, 0.32],
                    LandClass::Moss => [0.58, 0.62, 0.46],
                };
                let t = site.tree_cover.data[k] as f32 * 0.01 * 0.6;
                let c = [base[0] + ([0.16, 0.33, 0.15][0] - base[0]) * t, base[1] + (0.33 - base[1]) * t, base[2] + (0.15 - base[2]) * t];
                // Light from the north-west: slopes facing it are bright.
                let s = 3usize.max(n / px);
                let gx = (h(i + s, j) - h(i.saturating_sub(s), j)) / (2.0 * s as f32 * CELL);
                let gy = (h(i, j + s) - h(i, j.saturating_sub(s))) / (2.0 * s as f32 * CELL);
                let shade = (1.0 + 2.2 * (-gx + gy) * 0.7).clamp(0.55, 1.35);
                [c[0] * shade, c[1] * shade, c[2] * shade]
            };
            let o = (r * px + col) * 4;
            for q in 0..3 {
                out[o + q] = (rgb[q].clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    out
}
