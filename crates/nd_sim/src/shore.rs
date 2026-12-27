//! [waterfront] The shore as the city uses it: lots that run down to the
//! water, public beaches, and the private jetties businesses on the water
//! build for themselves.
//!
//! - **Waterfront lots.** Where a street or path runs within
//!   [`crate::zoning::SHORE_REACH`] of a river, lake or the sea, the land
//!   between it and the water is parcelled the whole way down to the
//!   waterline (`zoning::generate_parcels_with`). Every lot knows its
//!   frontage on the water (`Lot::shore`); waterfront lots carry a land
//!   value premium, and the beach resorts, waterfront hotels, restaurants
//!   on piers, beach bars and boat rentals that live on the view open only
//!   on them (`crate::pressure`).
//! - **Public beaches.** A park painted as a beach (the Zone tool's
//!   "Public beach", a park sub-zone) on parcels that touch the water. Its
//!   layout is sand: a boardwalk from the way in down towards the water,
//!   and towel spots people walk to and lie on (the park's benches, so the
//!   seats system crowds it). A beach joins the walk graph only through a
//!   street or path it fronts, or a park next to it (`walk.rs`); one with
//!   neither is shut off ("no access"). How many go depends on the weather
//!   ([`beach_weather`]: nobody in the cold or the rain, Arctic beaches are
//!   empty), the hour, and the people within reach; ground or water fouled
//!   by dirty industry closes it ([`BEACH_CLOSE_AT`]) with a sign until it
//!   clears. Open beaches lift the land around, cheer the households near
//!   them and draw tourists.
//! - **Private jetties.** A fishing company, a fish works or a shipping
//!   and industrial business on a waterfront lot whose water is navigable
//!   (the sea, a lake, a river at least [`NAVIGABLE_RIVER`] wide) builds a
//!   small jetty of its own ([`plan_jetty`]): a trawler's berth, or a quay
//!   where a coaster lands its imports at the sea price. Pier restaurants
//!   and boat rentals get a pier or a pontoon the same way.
//!
//! Pure data and rules here; the world side is `world/shore.rs`. Nothing
//! here draws a random number: choices hash the seed.

use crate::buildings::{BuildingId, Tier};
use crate::geom::{distance_to_outline, point_in_polygon, polygon_area};
use crate::landscape::{Landscape, WaterKind};
use crate::park::{pull_inside, ParkLayout};
use crate::traffic::Cargo;
use crate::weather::Spell;
use crate::zoning::Lot;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The park sub-zone a beach is painted with (`Gesture::ParcelZone`'s
/// sub-zone string).
pub const BEACH_SUBZONE: &str = "beach";
/// Contamination over the sand or the water off it that closes a beach,
/// and the level it must fall below to open again.
pub const BEACH_CLOSE_AT: f32 = 0.2;
pub const BEACH_REOPEN_AT: f32 = 0.12;
/// Square metres of sand per bather before a beach is crowded.
pub const M2_PER_BATHER: f32 = 16.0;
/// What an open beach does for the land round it: (radius, lift).
pub const BEACH_LIFT: (f32, f32) = (240.0, 0.16);
/// The premium a waterfront lot carries: (radius, lift at full frontage).
pub const WATERFRONT_LIFT: (f32, f32) = (55.0, 0.12);
/// Frontage (m) at which a lot takes the whole premium.
pub const FULL_FRONTAGE: f32 = 30.0;
/// Households this close (straight line) to an open beach are cheered by it.
pub const BEACH_HAPPY_REACH: f32 = 700.0;
/// Narrowest river a jetty's boats can use. Lakes and the sea always do.
pub const NAVIGABLE_RIVER: f32 = 18.0;
/// What a private jetty costs the business that builds it (it waits until
/// it has a fifth more than that).
pub const JETTY_COST: f32 = 600.0;
/// Hours a load ordered through a private cargo jetty takes to come in.
pub const JETTY_LEAD_HOURS: u64 = 5;
/// Residents within this of a beach (straight line) count as its catchment.
pub const BEACH_CATCHMENT: f32 = 1500.0;
/// Share of a beach's catchment on the sand at the best hour of a perfect day.
pub const PEAK_SHARE: f32 = 0.08;

/// How inviting the beach is, `0..1`, for the air temperature, the sky,
/// the spell and the hour: nobody below 12 °C or in a storm, few under a
/// sky heavy enough to rain, the crowd building from the morning to a
/// mid-afternoon peak and nearly gone after dark (a few night swimmers
/// under the string lights).
pub fn beach_weather(temp_c: f32, cloud: f32, spell: Spell, hour: f32) -> f32 {
    if spell == Spell::Storm {
        return 0.0;
    }
    let smooth = crate::geom::smoothstep;
    let warm = smooth(12.0, 26.0, temp_c) * (1.0 - 0.6 * smooth(38.0, 46.0, temp_c));
    // Heavy cloud reads as rain.
    let sky = if cloud > 0.82 { 0.15 } else if cloud > 0.6 { 0.55 } else { 1.0 - 0.3 * cloud };
    let h = hour.rem_euclid(24.0);
    // [r31-island] (PT31-8) By the sun (up at 06:00, down at 18:00,
    // `power::sun_direction`): the crowd builds through the morning to a
    // peak 11-16, thins through the late afternoon and is gone by dusk; it
    // went on to 21:00 (a fifth of the peak at 20:00) and kept 3% all night.
    let day = if (7.0..BEACH_DUSK).contains(&h) {
        let up = smooth(7.0, 11.0, h);
        let down = 1.0 - smooth(16.0, BEACH_DUSK, h);
        0.06 + 0.94 * up.min(down)
    } else {
        0.0
    };
    (warm * sky * day).clamp(0.0, 1.0)
}

/// [r31-island] (PT31-8) Hour (of the day, fractional) the sand empties:
/// an hour after sunset (18:00), the last light.
pub const BEACH_DUSK: f32 = 19.0;
/// [r31-island] (PT31-8) Umbrellas are furled and packed away from half an
/// hour after sunset until the morning.
pub const UMBRELLAS_DOWN: f32 = 18.5;
pub const UMBRELLAS_UP: f32 = 7.0;
/// [r31-island] (PT31-8) Most people round a beach's bonfire after dark
/// (its hours and the fire ban: `wild::evening_fire_lit`).
pub const BONFIRE_GROUP: usize = 6;

/// [r31-island] (PT31-8) Umbrellas furled and towels packed away (the
/// hour of the day, fractional): after sunset and before the morning.
pub fn umbrellas_down(hour: f32) -> bool {
    let h = hour.rem_euclid(24.0);
    !(UMBRELLAS_UP..UMBRELLAS_DOWN).contains(&h)
}

/// [r45-crowd] The towel spots of a beach in the order they are taken, the last
/// of them the first packed away again: `n` spots, by its building's seed.
pub fn towel_order(n: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|i| mix(seed ^ 0x7031, *i as u64));
    order
}

/// How many of them have their towel out, `packed` quarters of all packed away
/// (`World::sand_packed`).
pub fn towels_out(n: usize, packed: u8) -> usize {
    n * (4 - packed.min(4) as usize) / 4
}

/// [r31-island] (PT31-8) After dusk: nobody stays on the sand but a
/// bonfire group or two (and walkers passing along the boardwalk).
pub fn beach_dark(hour: f32) -> bool {
    let h = hour.rem_euclid(24.0);
    !(6.0..BEACH_DUSK).contains(&h)
}

/// [r31-island] (PT31-8) Whether a beach has a bonfire tonight: about one
/// big beach in three, a hash of the beach and the day; never on a small
/// strip of sand.
pub fn bonfire_tonight(beach_seed: u64, day: u64, area: f32) -> bool {
    area >= 1500.0 && crate::hash::hash01(beach_seed, day, 0xF12E) < 0.35
}

/// Is this water a boat can work: the sea, a lake, or a river wide enough?
pub fn navigable(kind: WaterKind, width: f32) -> bool {
    match kind {
        WaterKind::Sea | WaterKind::Lake => true,
        WaterKind::River => width >= NAVIGABLE_RIVER,
        WaterKind::Stream => false,
    }
}

/// A beach's name from its seed: fictional, like every name in the city.
pub fn beach_name(seed: u64) -> String {
    const FIRST: [&str; 16] = ["Coral", "Driftwood", "Saltglass", "Tidewater", "Moonrise", "Cobalt", "Seaglass", "Lantern", "Sunset", "Pearl", "Static", "Halcyon", "Palisade", "Kestrel", "Marigold", "Ember"];
    const LAST: [&str; 6] = ["Beach", "Sands", "Strand", "Cove", "Shore", "Beach"];
    let h = mix(seed, 0xBEAC);
    format!("{} {}", FIRST[(h % 16) as usize], LAST[((h >> 8) % 6) as usize])
}

/// [r19-qa2] Whether `name` is one `beach_name` makes.
pub fn is_beach_name(name: &str) -> bool {
    name.split_once(' ').is_some_and(|(_, last)| ["Beach", "Sands", "Strand", "Cove", "Shore"].contains(&last))
}

/// A waterfront trade's name from its seed (fictional, like every name in
/// the city), or None for any other business.
pub fn trade_name(kind: crate::market::BusinessKind, seed: u64) -> Option<String> {
    use crate::market::BusinessKind as B;
    const PLACE: [&str; 12] = ["Coral", "Lagoon", "Tidewater", "Neon Tide", "Seaglass", "Moonwake", "Palmetto", "Saltwind", "Azure", "Driftline", "Halcyon", "Brightwater"];
    let h = mix(seed, 0x7EAD);
    let place = PLACE[(h % PLACE.len() as u64) as usize];
    let pick = |v: &[&str]| v[((h >> 8) % v.len() as u64) as usize].to_string();
    Some(match kind {
        B::BeachResort => format!("{place} {}", pick(&["Resort", "Beach Resort", "Bay Resort", "Sands Resort", "Club"])),
        B::PierRestaurant => format!("{} {place}", pick(&["The Pier at", "Salt & Ember,", "Tables at", "Oyster Deck,"])),
        B::BeachBar => format!("{place} {}", pick(&["Beach Bar", "Shack", "Tiki Bar", "Cabana Bar"])),
        B::BoatRental => format!("{place} {}", pick(&["Boat Hire", "Kayaks & Pedalos", "Watersports", "Paddle Co."])),
        _ => return None,
    })
}

use crate::hash::mix2 as mix;

/// The way down to the water on a beach lot, and the towel spots: a
/// boardwalk from the entrance (the street side, or the side nearest the
/// lot's middle for a beach reached through a park) towards the water,
/// and spots on a loose grid across the sand, each facing the water. The
/// spots are the lot's benches: people walk to one and lie down.
pub fn plan_beach(lot: &Lot, tier: Tier) -> ParkLayout {
    plan_beach_with(lot, tier, &[])
}

/// [beaches] (H2) Public beach lots that share a side (2 m or more of
/// edge): each group is one beach. Every beach lot is in exactly one
/// group (a lone lot is a group of one); groups and their lots sorted.
pub fn beach_groups(lots: &slotmap::SlotMap<crate::zoning::LotId, Lot>) -> Vec<Vec<crate::zoning::LotId>> {
    let ids: Vec<crate::zoning::LotId> = lots.iter().filter(|(_, l)| l.shore.beach && l.land_use == crate::zoning::LandUse::Park && l.polygon.len() >= 3).map(|(id, _)| id).collect();
    groups_of(&ids, |a, b| abutting(&lots[a].polygon, &lots[b].polygon))
}

/// Do two outlines share 2 m or more of edge?
pub fn touching(a: &[Vec2], b: &[Vec2]) -> bool {
    let (na, nb) = (a.len(), b.len());
    (0..na).any(|i| (0..nb).any(|j| crate::geom::shared_stretch(a[i], a[(i + 1) % na], b[j], b[(j + 1) % nb]).is_some_and(|(lo, hi)| hi - lo >= 2.0)))
}

/// [QA3-7] The widest gap between two beach lots that are still one beach:
/// a footpath or the strip between parcels of one painted run, never a
/// street (a street and its pavements are 13 m or more).
pub const BEACH_JOIN_GAP: f32 = 8.0;

/// [QA3-7] Two beach outlines of one run: touching, or with sides facing
/// each other across a gap of at most [`BEACH_JOIN_GAP`] along 2 m or more.
/// A 400 m strip painted in Demo Bay became nine beaches, nine names and
/// nine alert lines: its parcels lie a few metres apart, never sharing an
/// edge.
pub fn abutting(a: &[Vec2], b: &[Vec2]) -> bool {
    if touching(a, b) {
        return true;
    }
    let (na, nb) = (a.len(), b.len());
    (0..na).any(|i| {
        let (p0, p1) = (a[i], a[(i + 1) % na]);
        let len = p0.distance(p1);
        if len < 2.0 {
            return false;
        }
        let d = (p1 - p0) / len;
        let n = Vec2::new(-d.y, d.x);
        (0..nb).any(|j| {
            let (q0, q1) = (b[j], b[(j + 1) % nb]);
            let e = q1 - q0;
            if e.length() < 2.0 || d.perp_dot(e.normalize()).abs() > 0.1 {
                return false;
            }
            let (g0, g1) = ((q0 - p0).dot(n), (q1 - p0).dot(n));
            if g0.abs() > BEACH_JOIN_GAP || g1.abs() > BEACH_JOIN_GAP {
                return false;
            }
            let (t0, t1) = ((q0 - p0).dot(d), (q1 - p0).dot(d));
            let (lo, hi) = (t0.min(t1).max(0.0), t0.max(t1).min(len));
            hi - lo >= 2.0
        })
    })
}

/// The connected groups of `ids` under `joined`, each sorted, sorted.
pub fn groups_of<K: Copy + Ord>(ids: &[K], joined: impl Fn(K, K) -> bool) -> Vec<Vec<K>> {
    let n = ids.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in (i + 1)..n {
            if joined(ids[i], ids[j]) {
                adj[i].push(j);
                adj[j].push(i);
            }
        }
    }
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n {
        if seen[s] {
            continue;
        }
        let mut stack = vec![s];
        seen[s] = true;
        let mut group = Vec::new();
        while let Some(i) = stack.pop() {
            group.push(ids[i]);
            for &j in &adj[i] {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        group.sort();
        out.push(group);
    }
    out.sort();
    out
}

/// [r45-crowd] A beach this much under the sidewalk has a wall along the
/// street, and steps down it at its door, meters.
pub const PROMENADE_FROM: f32 = 0.3;

/// [r45-crowd] The door of a beach lot, the way in from it (straight across
/// the lot's street edge), and how far in its steps down from the street may
/// end (`World::beach_steps`), meters: in the upper part of the sand. The
/// boardwalk goes straight on that far before it turns for the water.
pub fn beach_door(lot: &Lot) -> (Vec2, Vec2, f32) {
    let door = lot.entrance();
    let across = (lot.front_edge[1] - lot.front_edge[0]).normalize_or_zero().perp();
    let inward = if across.dot(lot.center - door) < 0.0 { -across } else { across };
    let deep = (1..=27).take_while(|k| point_in_polygon(door + inward * *k as f32, &lot.polygon)).count();
    (door, inward, (deep as f32 * 0.6).min(16.0))
}

/// [`plan_beach`] for a lot of a beach of several (H2): towel spots may
/// come up to the `seams` it shares with the others (a metre off, so the
/// sand reads as one beach, not lots fenced by bare strips).
pub fn plan_beach_with(lot: &Lot, tier: Tier, seams: &[(Vec2, Vec2)]) -> ParkLayout {
    let poly = &lot.polygon;
    let sea = if lot.shore.seaward != Vec2::ZERO { lot.shore.seaward } else { -lot.front_dir };
    let entrance = pull_inside(poly, lot.entrance() - lot.front_dir * 1.5, lot.center);
    // [r45-crowd] Straight down the steps, and on from their foot.
    let (door, inward, steps) = beach_door(lot);
    let foot = pull_inside(poly, door + inward * steps, lot.center);
    // The waterline: the far end of the lot towards the water.
    let reach = poly.iter().map(|p| (*p - foot).dot(sea)).fold(0.0f32, f32::max);
    let down = pull_inside(poly, foot + sea * (reach - 6.0).max(2.0), lot.center);
    let mid = foot.lerp(down, 0.5);
    let walk = vec![entrance, foot, mid, down];
    let facing = sea.y.atan2(sea.x);
    let mut benches: Vec<(Vec2, f32)> = Vec::new();
    let along = Vec2::new(-sea.y, sea.x);
    let area = polygon_area(poly).abs();
    let cap = (area / 26.0).clamp(4.0, 90.0) as usize;
    let (spacing_u, spacing_v) = (4.2f32, 4.8f32);
    let (u0, u1) = poly.iter().map(|p| p.dot(along)).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (v0, v1) = crate::geom::extents(poly, sea);
    let seed = (lot.center.x.to_bits() as u64) << 32 | lot.center.y.to_bits() as u64;
    // Rows from the water's edge back up the sand, staggered.
    let mut row = 0;
    let mut v = v1 - 4.0;
    while v > v0 + 3.0 && benches.len() < cap {
        let shift = if row % 2 == 0 { 0.0 } else { spacing_u * 0.5 };
        let mut u = u0 + 2.5 + shift;
        while u < u1 - 2.0 && benches.len() < cap {
            let jitter = (mix(seed, (row * 131 + benches.len()) as u64) % 1000) as f32 / 1000.0 - 0.5;
            let p = along * (u + jitter * 1.2) + sea * (v + jitter * 0.8);
            let clear_of_walk = walk.windows(2).all(|w| crate::geom::project_on_segment(p, w[0], w[1]).1.distance(p) > 2.2);
            let edge = distance_to_outline(p, poly);
            let by_seam = seams.iter().any(|(a, b)| crate::geom::project_on_segment(p, *a, *b).1.distance(p) <= edge + 0.3);
            if point_in_polygon(p, poly) && (edge > 2.0 || (by_seam && edge > 1.0)) && clear_of_walk {
                benches.push((p, facing + jitter * 0.4));
            }
            u += spacing_u;
        }
        v -= spacing_v;
        row += 1;
    }
    ParkLayout { paths: vec![walk], benches, ..ParkLayout::bare(tier, vec![entrance], area) }
}

/// [r12-odd-lots] Does a trade use the water off its lot: boats, a berth,
/// fish landed or a deck over it? Only these (and homes, which may keep a
/// boat) draw a pier or landing off a waterfront lot; a karaoke bar, an
/// office or a shop on the water does not get one for being there. The
/// trades that build a jetty of their own (`World::jetty_kind_for`) are
/// among them.
pub fn uses_water(kind: crate::market::BusinessKind) -> bool {
    use crate::market::BusinessKind as B;
    matches!(
        kind,
        B::Marina | B::FishingPort | B::Fishery | B::FishPlant | B::FishGutting | B::FishStickFactory | B::FishMarket | B::SeafoodRestaurant | B::PierRestaurant | B::BoatRental | B::BeachResort | B::BeachBar
    ) || crate::World::jetty_kind_for(kind).is_some()
}

/// What a private jetty is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JettyKind {
    /// A fishing company's: a trawler's berth.
    Fishing,
    /// A works' quay: a coaster lands its imports.
    Cargo,
    /// A restaurant's deck on piles over the water.
    Pier,
    /// A boat rental's floating pontoon of small boats.
    Pontoon,
}

impl JettyKind {
    pub fn label(self) -> &'static str {
        match self {
            JettyKind::Fishing => "fishing jetty",
            JettyKind::Cargo => "cargo quay",
            JettyKind::Pier => "restaurant pier",
            JettyKind::Pontoon => "boat pontoon",
        }
    }

    /// Length out over the water, and width, metres.
    pub fn size(self) -> (f32, f32) {
        match self {
            JettyKind::Fishing => (26.0, 3.5),
            JettyKind::Cargo => (22.0, 7.0),
            JettyKind::Pier => (16.0, 12.0),
            JettyKind::Pontoon => (20.0, 2.6),
        }
    }

    /// Boats that tie up at once: a small dock.
    pub fn berths(self) -> u32 {
        match self {
            JettyKind::Fishing => 1,
            JettyKind::Cargo => 1,
            JettyKind::Pier => 0,
            JettyKind::Pontoon => 6,
        }
    }
}

/// A business's own small dock on the water off its lot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jetty {
    pub kind: JettyKind,
    /// On the shore, and the end out over the water.
    pub root: Vec2,
    pub tip: Vec2,
    /// Where a boat lies alongside.
    pub berth: Vec2,
    /// Unit vector out over the water.
    pub seaward: Vec2,
    pub water: WaterKind,
    /// Built on this tick.
    pub built: u64,
    /// Loads landed at it, all time.
    #[serde(default)]
    pub loads: u32,
    /// [sweep-visual] Tick the last load was landed (a cargo quay's
    /// coaster lies alongside unloading, then sails), 0 for none yet.
    #[serde(default)]
    pub last_load: u64,
}

/// Where a jetty of `kind` goes off a lot: at the middle of its stretch
/// of waterline, square to the shore, out into water a boat can work.
/// `Err` says why not.
pub fn plan_jetty(lot: &Lot, land: &Landscape, kind: JettyKind) -> Result<Jetty, &'static str> {
    if !lot.shore.is_waterfront() || land.is_flat() {
        return Err("the lot does not reach the water");
    }
    let sea = lot.shore.seaward;
    // The edge midpoint furthest out towards the water.
    let n = lot.polygon.len();
    let start = (0..n)
        .map(|i| lot.polygon[i].lerp(lot.polygon[(i + 1) % n], 0.5))
        .max_by(|a, b| a.dot(sea).total_cmp(&b.dot(sea)))
        .ok_or("no outline")?;
    let shore = land.nearest_shore(start - sea * 3.0, 25.0).ok_or("the lot does not reach the water")?;
    let w = shore.water;
    if !navigable(w.kind, w.width) {
        return Err(match w.kind {
            WaterKind::Stream => "a stream is too narrow for boats",
            _ => "the river is too narrow here for boats",
        });
    }
    let (len, _) = kind.size();
    let len = if w.width.is_finite() { len.min(w.width * 0.35) } else { len };
    let seaward = shore.seaward;
    let root = shore.point - seaward * 3.0;
    let tip = shore.point + seaward * len;
    if !land.is_water(tip) || !land.is_water(shore.point + seaward * (len * 0.5)) {
        return Err("open water is too far out from this lot");
    }
    let side = Vec2::new(-seaward.y, seaward.x);
    let berth = shore.point + seaward * (len * 0.7) + side * (kind.size().1 * 0.5 + 3.0);
    Ok(Jetty { kind, root, tip, berth, seaward, water: w.kind, built: 0, loads: 0, last_load: 0 })
}

/// How a beach is doing now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BeachState {
    pub name: String,
    /// Reached on foot from a street, a path or a park.
    pub access: bool,
    /// Open to bathers (not fouled).
    pub open: bool,
    /// Why it is closed, or has no visitors, in words.
    pub note: Option<String>,
    /// People on the sand and in the water now, by the hour's reckoning
    /// (citizens and visitors from out of town).
    pub visitors: u32,
    /// Of them, in the water.
    pub swimmers: u32,
    /// The crowd the hour would bring, before rounding to people.
    pub draw: f32,
    /// Citizens and tourists actually there (the sim's own people).
    pub people_here: u32,
    /// The comfortable crowd for its sand.
    pub capacity: u32,
    /// Most at once today, and the day's bather-hours.
    pub peak_today: u32,
    pub visits_today: u32,
    pub visits_yesterday: u32,
    /// How inviting it is now (weather and hour), `0..1`.
    pub appeal: f32,
    /// Worst contamination over the sand and the water off it.
    pub contamination: f32,
    /// Residents within reach.
    pub catchment: u32,
    /// What the beach looked like when last drawn (crowd bucket, shut,
    /// night), to redraw it only when that changes.
    #[serde(skip)]
    pub shown: u32,
    /// [beaches] (H2) The other park buildings of a beach of several lots
    /// side by side (this one, the anchor, holds the beach's one name and
    /// state), and all its lots with their sand together.
    pub members: Vec<BuildingId>,
    pub lots: Vec<crate::zoning::LotId>,
    pub area: f32,
    /// [r31-island] (PT31-8) Tonight's bonfire on the sand, if the beach
    /// has one: the group that stays after dark sits round it.
    pub fire: Option<Vec2>,
}

impl BeachState {
    pub fn crowded(&self) -> bool {
        self.capacity > 0 && self.visitors > self.capacity
    }

    /// Open and reachable: people go.
    pub fn usable(&self) -> bool {
        self.access && self.open
    }
}

/// The saved waterfront state (`World::shore`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShoreState {
    /// Parcels along a road near the water reach down to it. True for
    /// cities started since; a save from before keeps the parcels it was
    /// cut with (lots reshaped under standing buildings would be pulled
    /// down), and can switch it on (`World::set_waterfront_parcels`).
    pub reach_water: bool,
    /// Beaches by the park building on their lot.
    pub beaches: BTreeMap<BuildingId, BeachState>,
    /// Private jetties by the business that built them.
    pub jetties: BTreeMap<BuildingId, Jetty>,
    /// Loads coming in by a private quay: the buyer, the goods, the tick
    /// they land.
    pub inbound: Vec<(BuildingId, Cargo, u64)>,
    /// The walk graph version beach access was last read for.
    #[serde(skip)]
    pub access_version: u64,
    /// [r31-island] (PT31-8) Whether the waterfront trades' umbrellas were
    /// last drawn furled (they are redrawn when that changes, at dusk and
    /// in the morning). Not saved: a load draws them as the hour has them.
    #[serde(skip)]
    pub umbrellas_furled: Option<bool>,
    /// [r30-water] Lots of a real-site city cut against the water outlines
    /// from before r30 (stair-stepped along the grid): their frontage on
    /// the water is still judged by those outlines, so loading an older
    /// city changes no lot's waterfront. A lot cut since (where the player
    /// changed the roads) is judged by the smooth waterline it was cut
    /// against. Filled by save migration 15; ids of lots gone are dropped.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub stair_lots: std::collections::BTreeSet<crate::zoning::LotId>,
}

impl ShoreState {
    /// The beach a park building is (part of): its own state, or the
    /// state of the beach it was merged into.
    pub fn beach(&self, b: BuildingId) -> Option<&BeachState> {
        self.beaches.get(&self.beach_anchor(b)?)
    }

    /// [beaches] (H2) The building that holds the state of the beach `b`
    /// is part of (`b` itself for a beach of one lot or the anchor).
    pub fn beach_anchor(&self, b: BuildingId) -> Option<BuildingId> {
        if self.beaches.contains_key(&b) {
            return Some(b);
        }
        self.beaches.iter().find(|(_, s)| s.members.contains(&b)).map(|(a, _)| *a)
    }

    /// Bathers on every beach now.
    pub fn bathers(&self) -> u32 {
        self.beaches.values().map(|b| b.visitors).sum()
    }
}

/// [r33-fixes] The trades whose look on the water has umbrellas that are
/// furled after sunset (`umbrellas_down`; drawn by `nd_procgen`'s
/// `buildings/shore.rs`: the beach resort, the beach bar and a hotel on the
/// water's terrace).
pub fn umbrella_trade(kind: crate::market::BusinessKind) -> bool {
    use crate::market::BusinessKind as K;
    matches!(kind, K::BeachResort | K::BeachBar | K::Hotel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beach_lots_a_path_apart_are_one_beach_but_not_across_a_street() {
        // [QA3-7]
        let sq = |x0: f32, x1: f32| vec![Vec2::new(x0, 0.0), Vec2::new(x1, 0.0), Vec2::new(x1, 40.0), Vec2::new(x0, 40.0)];
        assert!(abutting(&sq(0.0, 40.0), &sq(40.0, 80.0)), "sharing a side");
        assert!(abutting(&sq(0.0, 40.0), &sq(44.0, 84.0)), "a 4 m path apart");
        assert!(!abutting(&sq(0.0, 40.0), &sq(55.0, 95.0)), "a street apart");
        let corner = vec![Vec2::new(44.0, 41.0), Vec2::new(84.0, 41.0), Vec2::new(84.0, 80.0), Vec2::new(44.0, 80.0)];
        assert!(!abutting(&sq(0.0, 40.0), &corner), "corner to corner only");
    }

    #[test]
    fn beach_weather_wants_warmth_sun_and_daylight() {
        let best = beach_weather(30.0, 0.1, Spell::Normal, 14.0);
        assert!(best > 0.8, "{best}");
        assert!(beach_weather(5.0, 0.1, Spell::Normal, 14.0) < 0.01, "cold");
        assert!(beach_weather(-6.0, 0.5, Spell::Normal, 14.0) == 0.0, "arctic");
        assert!(beach_weather(30.0, 0.9, Spell::Normal, 14.0) < best * 0.2, "rain");
        assert_eq!(beach_weather(30.0, 0.1, Spell::Storm, 14.0), 0.0);
        assert!(beach_weather(30.0, 0.1, Spell::Normal, 2.0) < 0.05, "night");
        assert!(beach_weather(30.0, 0.1, Spell::Normal, 9.0) < best, "morning builds");
    }

    /// [r31-island] (PT31-8) Crowds by day, nobody after dusk; umbrellas
    /// down after sunset.
    #[test]
    fn the_sand_empties_at_dusk_and_the_umbrellas_come_down() {
        let at = |h: f32| beach_weather(28.0, 0.1, Spell::Normal, h);
        let peak = at(14.0);
        assert!(at(18.0) < peak * 0.45, "late afternoon thins: {} vs {peak}", at(18.0));
        assert!(at(19.0) < peak * 0.12, "dusk: {}", at(19.0));
        for h in [19.5, 20.0, 21.0, 23.0, 0.5, 3.0, 5.5] {
            assert_eq!(at(h), 0.0, "{h}:00");
            assert!(beach_dark(h) && umbrellas_down(h), "{h}:00");
        }
        for h in [8.0, 12.0, 17.0] {
            assert!(!beach_dark(h) && !umbrellas_down(h), "{h}:00");
        }
        assert!(umbrellas_down(18.75) && !beach_dark(18.75), "packed away at sunset, the last people leaving");
        // A fire on some big beaches, never on a strip of sand.
        let fires = (0..100).filter(|d| bonfire_tonight(7, *d, 3000.0)).count();
        assert!((15..55).contains(&fires), "{fires}");
        assert!((0..100).all(|d| !bonfire_tonight(7, d, 800.0)));
    }

    #[test]
    fn navigable_water_takes_boats() {
        assert!(navigable(WaterKind::Sea, f32::INFINITY));
        assert!(navigable(WaterKind::Lake, 80.0));
        assert!(navigable(WaterKind::River, 40.0));
        assert!(!navigable(WaterKind::River, 10.0));
        assert!(!navigable(WaterKind::Stream, 30.0));
    }

    #[test]
    fn beach_names_are_stable() {
        assert_eq!(beach_name(7), beach_name(7));
        assert!(beach_name(7).contains(' '));
        // [r19-qa2] Every name it makes reads as a beach name.
        assert!((0..200).all(|s| is_beach_name(&beach_name(s))));
        assert!(!is_beach_name("Neon Commons"));
    }

    /// [r33-fixes] (r31 review (r)) `BeachState::fire` is a saved field
    /// added in round 31: a beach saved before it (no `fire`) loads with
    /// no fire (the struct is `#[serde(default)]`), and a fire round-trips.
    #[test]
    fn a_beach_saved_before_bonfires_loads_without_one() {
        let old: BeachState = ron::from_str("(visitors: 3, area: 120.0)").expect("an old beach loads");
        assert_eq!(old.fire, None);
        assert_eq!(old.visitors, 3);
        let lit = BeachState { fire: Some(Vec2::new(4.0, -2.0)), ..Default::default() };
        let back: BeachState = ron::from_str(&ron::to_string(&lit).unwrap()).unwrap();
        assert_eq!(back.fire, lit.fire);
    }
}
