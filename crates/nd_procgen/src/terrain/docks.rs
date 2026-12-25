//! [economy] Waterfront docks: moorings, pontoon layouts, the boats at a
//! marina's berths (their meshes are `boats`'), and the homes' own jetties.

use super::boats::{boat_look_mesh, boat_size, gates, BoatLook, CAR_GATE, GANGWAY, SUPERYACHT};
use super::*;

/// Height of a marina's floating pontoon decks above the water.
pub const PONTOON_DECK: f32 = nd_sim::ports::PONTOON_DECK;

/// A boat tied up at a dock: where (world x, z), which way its bow points
/// (radians, `atan2` of the bow direction, the convention of `Ship` poses)
/// and what kind of boat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mooring {
    pub pos: Vec2,
    pub yaw: f32,
    pub kind: ShipKind,
    /// [pt-visual] How the boat there looks.
    pub look: BoatLook,
    /// [pt-visual] Taken: an owner keeps a boat there (`Port::moored`).
    pub present: bool,
}

/// The water side of a marina or fishing port beyond its main pier: extra
/// deck pieces (finger pontoons, a T-head quay), each `(from, to, width)`,
/// and the boats moored at them.
#[derive(Clone, Debug, Default)]
pub struct DockLayout {
    pub decks: Vec<(Vec2, Vec2, f32)>,
    pub boats: Vec<Mooring>,
}

/// Where the boats of a marina or fishing port lie at their berths, up to
/// `PortKind::berths()` of them (fewer where the water is too narrow or
/// the pier too short): small boats on finger pontoons off a marina's
/// pontoon (yachts too, on longer fingers, at a large marina), trawlers
/// alongside a fishing port's quay and its T-head. Deterministic from the
/// port. Other kinds of dock have none.
pub fn moorings(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> Vec<Mooring> {
    dock_layout(port, land).boats.into_iter().filter(|m| m.look != BoatLook::Superyacht).collect()
}

/// The decks and moorings of a waterfront dock (see [`moorings`]).
pub fn dock_layout(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> DockLayout {
    let mut out = DockLayout::default();
    let kind = port.kind;
    if !(kind.is_marina() || kind.is_fishing()) {
        return out;
    }
    let berths = kind.berths() as usize;
    let (_, width) = kind.pier();
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    if len < 2.0 {
        return out;
    }
    let along = (tip - root) / len;
    let across = Vec2::new(-along.y, along.x);
    // Where the pier leaves the bank.
    let mut s_water = 0.0;
    while s_water < len && !land.is_water(root + along * s_water) {
        s_water += 1.0;
    }
    if kind.is_marina() {
        // [r18-water] Finger pontoons and berths as the sim lays them out
        // (`nd_sim::boats::marina_layout`): the residents' boats lie there.
        let (decks, laid) = nd_sim::boats::marina_layout(port, land);
        out.decks = decks;
        out.boats = laid.iter().map(|m| Mooring { pos: m.pos, yaw: m.yaw, kind: if m.yacht { ShipKind::Yacht } else { ShipKind::Sailboat }, look: BoatLook::Sailboat, present: true }).collect();
        // [pt-visual] Who keeps a boat here and what it is: the berths let
        // at the last count, in berth order, each in its look; a large
        // marina's superyachts at its outer pontoon.
        let moored = port.moored.unwrap_or(nd_sim::ports::Moored { berths_let: berths as u16, superyachts: 0 });
        let fill = (moored.berths_let as f32 / berths.max(1) as f32).clamp(0.0, 1.0);
        for (i, m) in out.boats.iter_mut().enumerate() {
            m.look = berth_look(port, i, m.kind, fill);
            m.present = i < moored.berths_let as usize;
        }
        let (decks, mut supers) = superyacht_berths(port, land);
        out.decks.extend(decks);
        for (k, m) in supers.iter_mut().enumerate() {
            m.present = k < moored.superyachts as usize;
        }
        out.boats.extend(supers);
    } else {
        // A quay with a T-head; the trawlers' berths are the sim's
        // (`nd_sim::fishing::quay_moorings`), so a boat out at sea leaves
        // its own berth empty.
        let head = nd_sim::fishing::quay_head(kind);
        out.decks.push((tip - across * head * 0.5, tip + across * head * 0.5, width));
        out.boats = nd_sim::fishing::quay_moorings(port, land).into_iter().map(|(pos, yaw)| Mooring { pos, yaw, kind: ShipKind::FishingBoat, look: BoatLook::Yacht, present: true }).collect();
    }
    out
}

/// How far in from the head of a ferry pier a gangway may come down on it:
/// from every ferry that calls there, however it is built, as it lies there
/// (`Port::ferry_quay`: the bow out).
fn landings(port: &nd_sim::ports::Port) -> Vec<f32> {
    let of = |kind: ShipKind, gates: &'static [f32]| {
        let middle = (port.pier[1] - port.ferry_quay(boat_size(kind).0, 1.0).at).dot(port.seaward);
        gates.iter().map(move |g| middle - g)
    };
    let mut out = Vec::new();
    if port.kind.is_ferry() {
        out.extend(nd_sim::livery::Livery::ALL.into_iter().flat_map(|l| of(ShipKind::Ferry, gates(l))));
    }
    if port.kind == PortKind::FerryTerminalLarge {
        out.extend(of(ShipKind::CarFerry, &[CAR_GATE]));
    }
    out
}

/// The place nearest to `want` that is `clear` of all that is `taken`.
fn nearest_clear(want: f32, clear: f32, taken: &[f32]) -> f32 {
    let free = |at: &f32| taken.iter().all(|t| (at - t).abs() > clear - 1e-3);
    let beside = taken.iter().flat_map(|t| [t - clear, t + clear]);
    std::iter::once(want).chain(beside).filter(free).min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs())).unwrap_or(want)
}

/// What stands on a ferry pier under its shelter (`nd_sim::ports`), meters in
/// from the pier's head: nothing where a gangway comes down.
pub(super) struct Shelter {
    /// The ends of its roof.
    pub roof: [f32; 2],
    /// The posts under it, the same along both sides.
    pub posts: Vec<f32>,
    /// The middles of the benches along one side.
    pub benches: Vec<f32>,
}

/// Half a bench's length on a ferry pier.
pub(super) const PIER_BENCH: f32 = 0.9;

/// The shelter of the ferry pier of `port`.
pub(super) fn shelter(port: &nd_sim::ports::Port) -> Shelter {
    let len = port.pier[0].distance(port.pier[1]);
    let [s0, s1] = nd_sim::ports::FERRY_SHELTER;
    let (from, to) = (len * (1.0 - s1), len * (1.0 - s0));
    let taken = landings(port);
    let bays = ((to - from) / 4.0).ceil().max(1.0) as i32;
    let bay = (to - from) / bays as f32;
    let mut posts: Vec<f32> = (0..=bays).map(|k| nearest_clear(from + bay * k as f32, GANGWAY + 0.17, &taken)).collect();
    // (Two that gave way to one gangway from either side may be side by side.)
    posts.sort_by(f32::total_cmp);
    posts.dedup_by(|next, kept| *next - *kept < 1.2);
    let mut benches: Vec<f32> = Vec::new();
    for k in 0..bays {
        let want = from + bay * (k as f32 + 0.5);
        let at = nearest_clear(want, GANGWAY + PIER_BENCH + 0.1, &taken);
        if (at - want).abs() < bay * 0.5 && benches.last().is_none_or(|b| at - b > PIER_BENCH * 2.0 + 0.1) {
            benches.push(at);
        }
    }
    let ends = posts.iter().fold([from, to], |e, p| [e[0].min(p - 0.3), e[1].max(p + 0.3)]);
    Shelter { roof: ends, posts, benches }
}

/// The heads of the bollards along both edges of a dock's pier, and along a
/// fishing port's quay (world space): what the boats alongside are made fast
/// to.
pub fn bollards(port: &nd_sim::ports::Port) -> Vec<glam::Vec3> {
    let (_, width) = port.kind.pier();
    let [root, tip] = port.pier;
    let y = port.deck_height() + 0.6;
    let mut out = Vec::new();
    let taken = landings(port);
    let mut along = |a: Vec2, b: Vec2, first: f32, step: f32| {
        let d = (b - a).normalize_or_zero();
        let across = Vec2::new(-d.y, d.x) * (width * 0.5 - 0.5);
        for k in 0..=((a.distance(b) - first) / step) as i32 {
            let p = b - d * nearest_clear(a.distance(b) - first - k as f32 * step, GANGWAY + 0.44, &taken);
            out.extend([p - across, p + across].map(|q| glam::Vec3::new(q.x, y, q.y)));
        }
    };
    along(root, tip, 0.0, 12.0);
    if port.kind.is_fishing() {
        let half = (tip - root).normalize_or_zero().perp() * nd_sim::fishing::quay_head(port.kind) * 0.5;
        along(tip - half, tip + half, 2.0, 8.0);
    }
    out
}

/// A point on a quay's edge, and the way in over the deck.
pub type QuayEdge = (Vec2, Vec2);

/// The nearest edge of a fishing port's quay to a boat at `p`.
pub fn quay_beside(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape, p: Vec2) -> Option<QuayEdge> {
    let decks = dock_layout(port, land).decks;
    let main = (port.pier[0], port.pier[1], port.kind.pier().1);
    decks.into_iter().chain([main]).map(|(a, b, w)| (nd_sim::geom::project_on_segment(p, a, b).1, w)).min_by(|x, y| (x.0.distance(p) - x.1 * 0.5).total_cmp(&(y.0.distance(p) - y.1 * 0.5))).map(|(q, w)| {
        let into = (q - p).normalize_or_zero();
        (q - into * w * 0.5, into)
    })
}

/// Where sampans lie about a fishing port's quay, `max` of them: alongside
/// the pier, behind the arms of its head and along the bank to both sides,
/// afloat and clear of the fishing boats' berths. Position and the bow's
/// heading (radians).
pub fn sampan_berths(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape, max: usize) -> Vec<(Vec2, f32)> {
    const LONG: f32 = 7.4;
    if !port.kind.is_fishing() {
        return Vec::new();
    }
    let (_, width) = port.kind.pier();
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    let along = (tip - root).normalize_or_zero();
    let across = Vec2::new(-along.y, along.x);
    let off = width * 0.5 + 1.5;
    let mut spots: Vec<(Vec2, Vec2)> = Vec::new();
    let mut s = len - off - 5.0;
    while s > 0.0 {
        spots.extend([1.0f32, -1.0].map(|side| (root + along * s + across * side * off, along * side)));
        s -= LONG;
    }
    let mut x = off + 5.0;
    while x < nd_sim::fishing::quay_head(port.kind) * 0.5 - 2.0 {
        spots.extend([1.0f32, -1.0].map(|side| (tip - along * off + across * side * x, across * side)));
        x += LONG;
    }
    for k in 1..=4 {
        for dir in [across, -across] {
            let at = root + dir * (off + LONG * k as f32);
            let afloat = |t: &f32| [-3.4f32, 0.0, 3.4].iter().all(|x| land.is_water(at + along * *t + dir * *x));
            // (A step off the bank.)
            spots.extend((0..24).map(|t| t as f32 * 0.5).find(afloat).map(|t| (at + along * (t + 1.5), dir)));
        }
    }
    let (l, b) = nd_sim::fishing::TRAWLER_SIZE;
    let taken = nd_sim::fishing::quay_moorings(port, land);
    let clear = |p: Vec2, dir: Vec2| {
        [-3.4f32, 0.0, 3.4].iter().all(|t| {
            let q = p + dir * *t;
            land.is_water(q)
                && taken.iter().all(|(m, yaw)| {
                    let d = q - *m;
                    let f = Vec2::from_angle(*yaw);
                    d.dot(f).abs() > l * 0.5 + 1.2 || d.perp_dot(f).abs() > b * 0.5 + 1.6
                })
        })
    };
    spots.retain(|(p, d)| clear(*p, *d));
    let seed = nd_sim::hash::mix2((port.center.x.to_bits() as u64) << 32 | port.center.y.to_bits() as u64, 0x5A3);
    let mut out: Vec<(Vec2, Vec2)> = Vec::new();
    let mut order: Vec<usize> = (0..spots.len()).collect();
    order.sort_by_key(|k| nd_sim::hash::mix2(seed, *k as u64));
    for k in order {
        // (Those about the corner where the head meets the pier may meet.)
        if out.len() < max && out.iter().all(|(p, _)| p.distance(spots[k].0) > LONG - 0.4) {
            out.push(spots[k]);
        }
    }
    out.into_iter().map(|(p, d)| (p, d.y.atan2(d.x))).collect()
}

// ── [pt-visual] marina looks: boats by owner, superyachts ───────────────────

/// The look of berth `i` of a marina, by its place and how full the
/// marina is: the fuller (the richer the town round it), the more of the
/// small berths take a speedboat and the yacht berths a catamaran.
pub fn berth_look(port: &nd_sim::ports::Port, i: usize, kind: ShipKind, fill: f32) -> BoatLook {
    let h = nd_sim::hash::mix2((port.center.x.to_bits() as u64) << 32 | port.center.y.to_bits() as u64, i as u64);
    let roll = (h % 1000) as f32 / 1000.0;
    match kind {
        ShipKind::Yacht => {
            if roll < 0.2 + 0.25 * fill {
                BoatLook::Catamaran
            } else {
                BoatLook::Yacht
            }
        }
        _ => {
            if roll < 0.15 + 0.35 * fill {
                BoatLook::Speedboat
            } else {
                BoatLook::Sailboat
            }
        }
    }
}

/// [pt-visual] The boats moored at every marina, drawn apart from the dock
/// works so a marina filling up (or a billionaire arriving) redraws only
/// its boats: the berths the town's owners have let (`Port::moored`), in
/// berth order, each in its look, and a large marina's superyachts on the
/// outer side of its T-head pontoon (`superyacht_berths`).
pub fn moored_boats(world: &nd_sim::World, palette: &Palette) -> Geometry {
    use glam::Vec3;
    let mut g = Geometry::default();
    let mut cache: Vec<(BoatLook, MeshData, MeshData)> = Vec::new();
    let land = &world.landscape;
    for port in world.ports.ports.values() {
        if !port.kind.is_marina() {
            continue;
        }
        let layout = dock_layout(port, land);
        // [r18-water] A berth with a resident's boat on it is drawn with
        // the boats (`nd_app::render::boats`), there or out on the water.
        let dock = port.building;
        for (k, m) in layout.boats.iter().enumerate().filter(|(_, m)| m.present) {
            if m.look != BoatLook::Superyacht && dock.is_some_and(|d| world.boats.at_berth(d, k as u16).is_some()) {
                continue;
            }
            let i = match cache.iter().position(|c| c.0 == m.look) {
                Some(i) => i,
                None => {
                    let (a, b) = boat_look_mesh(m.look, palette);
                    cache.push((m.look, a, b));
                    cache.len() - 1
                }
            };
            let at = Vec3::new(m.pos.x, WATER_LEVEL, m.pos.y);
            g.part(Surface::Panel).append_transformed(&cache[i].1, at, m.yaw);
            g.part(Surface::Glow).append_transformed(&cache[i].2, at, m.yaw);
        }
    }
    g
}

/// [pt-visual] Where a large marina's superyachts lie: side-to along an
/// outer pontoon beyond the pier's tip, in water deep and wide enough.
pub fn superyacht_berths(port: &nd_sim::ports::Port, land: &nd_sim::landscape::Landscape) -> (Vec<(Vec2, Vec2, f32)>, Vec<Mooring>) {
    let mut decks = Vec::new();
    let mut boats = Vec::new();
    if port.kind != nd_sim::ports::PortKind::MarinaLarge {
        return (decks, boats);
    }
    let [root, tip] = port.pier;
    let len = root.distance(tip);
    if len < 2.0 {
        return (decks, boats);
    }
    let along = (tip - root) / len;
    let across = Vec2::new(-along.y, along.x);
    let (l, b) = SUPERYACHT;
    let afloat = |p: Vec2| {
        [p, p + across * l * 0.5, p - across * l * 0.5, p + along * b * 0.5, p - along * b * 0.5, p + along * (b * 0.5 + 6.0)].iter().all(|q| land.is_water(*q))
    };
    // An outer pontoon off the tip, the yachts lying along its far side.
    let out = tip + along * 8.0;
    let head = l + 6.0;
    let n = nd_sim::ports::MAX_SUPERYACHTS as usize;
    let mut placed = 0;
    for k in 0..n {
        let off = (k as f32 - (n as f32 - 1.0) * 0.5) * (l + 4.0);
        let p = out + across * off + along * (b * 0.5 + 1.5);
        if !afloat(p) {
            continue;
        }
        let a = out + across * (off - head * 0.5);
        let e = out + across * (off + head * 0.5);
        if land.is_water(a) && land.is_water(e) {
            decks.push((a, e, 3.0));
        }
        boats.push(Mooring { pos: p, yaw: across.y.atan2(across.x), kind: ShipKind::Yacht, look: BoatLook::Superyacht, present: true });
        placed += 1;
    }
    if placed > 0 {
        decks.push((tip, out, 3.0));
    }
    (decks, boats)
}

/// The residents' own small docks off their waterfront homes: a timber
/// jetty from the bank on piles, a cleat or two, one per home with a boat
/// (`nd_sim::boats::Boat::jetty`).
pub fn home_jetties(world: &nd_sim::World, palette: &Palette) -> Geometry {
    use glam::Vec3;
    let mut g = Geometry::default();
    let mut seen: Vec<nd_sim::BuildingId> = Vec::new();
    let wood = mul(palette.wood, 0.85);
    for b in world.boats.boats.values() {
        let Some([root, tip]) = b.jetty else { continue };
        if seen.contains(&b.dock) {
            continue;
        }
        seen.push(b.dock);
        let deck = WATER_LEVEL + 0.55;
        let d = (tip - root).normalize_or_zero();
        let side = Vec2::new(-d.y, d.x);
        g.part(Surface::Wood).slab(Vec3::new(root.x, deck, root.y), Vec3::new(tip.x, deck, tip.y), 1.6, 0.25, rgba(wood));
        let n = (root.distance(tip) / 3.0).ceil().max(1.0) as i32;
        for k in 0..=n {
            let q = root.lerp(tip, k as f32 / n as f32);
            for s in [-0.7f32, 0.7] {
                let p = q + side * s;
                g.part(Surface::Wood).cylinder(p, 0.12, 0.12, WATER_LEVEL - 1.5, deck + if k == n { 0.6 } else { 0.0 }, 5, rgba(mul(palette.wood, 0.55)));
            }
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::landscape::{LandscapeParams, LandscapePreset};
    use nd_sim::{BuildingId, PortKind, World, WorldConfig};

    /// A river town with a dock of each of these kinds on its bank.
    fn river(kinds: &[PortKind]) -> (World, Vec<BuildingId>) {
        let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
        w.economy.treasury = 1_000_000.0;
        let r = &w.landscape.rivers[0];
        let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
        let flow = r.flow(r.nearest(p).0);
        let bank = r.width * 0.5 + 20.0;
        let n = Vec2::new(-flow.y, flow.x) * if Vec2::new(-flow.y, flow.x).dot(-p) < 0.0 { -1.0 } else { 1.0 };
        let mut out = Vec::new();
        for (k, kind) in kinds.iter().enumerate() {
            let at = |t: i32| p + flow * ((k as f32 * 2.0 + t as f32 * 0.5 - 4.0) * 110.0) + n * bank;
            out.push((0..8).find_map(|t| w.place_port(*kind, at(t)).ok()).unwrap_or_else(|| panic!("no place for a {kind:?}")));
        }
        w.open_civic_sites();
        (w, out)
    }

    /// The ferries' gangways are made for where the sim has them lie: so far
    /// off the pier, and its deck so high.
    #[test]
    fn a_ferry_lies_where_its_gangway_reaches() {
        use crate::terrain::boats::{boat_size, CAR_QUAY, PIER, QUAY};
        let (w, ids) = river(&[PortKind::FerryTerminal, PortKind::FerryTerminalLarge]);
        for (id, kind, off) in [(ids[0], ShipKind::Ferry, QUAY), (ids[1], ShipKind::CarFerry, CAR_QUAY)] {
            let port = w.ports.port_of(id).unwrap();
            assert!((port.deck_height() - PIER).abs() < 1e-3);
            for side in [1.0f32, -1.0] {
                let lies = port.ferry_quay(boat_size(kind).0, side);
                let axis = nd_sim::geom::project_on_segment(lies.at, port.pier[0], port.pier[1]).1;
                let edge = axis.distance(lies.at) - port.kind.pier().1 * 0.5;
                assert!((edge - off).abs() < 0.02, "a {kind:?} lies {edge:.2} m off its pier, its gangway is made for {off:.2}");
            }
        }
    }

    /// Whether the boxes (middle, bow's way, half length and half beam) meet.
    fn meet(a: (Vec2, f32, Vec2), b: (Vec2, f32, Vec2)) -> bool {
        let axes = [a.1, b.1].map(Vec2::from_angle);
        axes.iter().flat_map(|d| [*d, d.perp()]).all(|axis| {
            let half = |(_, yaw, h): (Vec2, f32, Vec2)| { let d = Vec2::from_angle(yaw); (d.dot(axis) * h.x).abs() + (d.perp().dot(axis) * h.y).abs() };
            (a.0 - b.0).dot(axis).abs() < half(a) + half(b)
        })
    }

    /// Sampans lie beside a fishing port's quay: afloat, not under its decks,
    /// clear of the fishing boats and of each other.
    #[test]
    fn sampans_have_water_of_their_own() {
        let (w, ids) = river(&[PortKind::FishingPortSmall, PortKind::FishingPortLarge]);
        for id in ids {
            let port = w.ports.port_of(id).unwrap();
            let all = sampan_berths(port, &w.landscape, 6);
            assert!(all.len() >= 2, "{:?} has room for {} sampans", port.kind, all.len());
            let hull = |(p, yaw): (Vec2, f32)| (p, yaw, Vec2::new(3.2, 0.92));
            let (l, b) = nd_sim::fishing::TRAWLER_SIZE;
            let layout = dock_layout(port, &w.landscape);
            let pier = (port.pier[0], port.pier[1], port.kind.pier().1);
            for (k, s) in all.iter().enumerate() {
                let d = Vec2::from_angle(s.1);
                assert!([-3.2f32, 0.0, 3.2].iter().all(|t| w.landscape.is_water(s.0 + d * *t)), "a sampan aground at {}", s.0);
                for (a, z, wide) in layout.decks.iter().copied().chain([pier]) {
                    let deck = ((a + z) * 0.5, (z - a).y.atan2((z - a).x), Vec2::new(a.distance(z) * 0.5, wide * 0.5));
                    assert!(!meet(hull(*s), deck), "{:?}: the sampan at {} is under a deck", port.kind, s.0);
                }
                for m in &layout.boats {
                    assert!(!meet(hull(*s), (m.pos, m.yaw, Vec2::new(l, b) * 0.5)), "{:?}: the sampan at {} is in a fishing boat's berth", port.kind, s.0);
                }
                assert!(all[..k].iter().all(|o| !meet(hull(*s), hull(*o))), "two sampans at {}", s.0);
            }
        }
    }

    /// Whatever ferry calls, nothing stands on the pier where its gangway
    /// comes down, and there is something to sit on.
    #[test]
    fn a_gangway_comes_down_on_a_clear_pier() {
        let (w, ids) = river(&[PortKind::FerryTerminal, PortKind::FerryTerminalLarge]);
        for id in ids {
            let mut port = w.ports.port_of(id).unwrap().clone();
            // (Piers reach out to deep enough water.)
            for reach in 0..30 {
                port.pier[1] = port.pier[0] + port.seaward * (port.kind.pier().0 + reach as f32);
                let len = port.pier[0].distance(port.pier[1]);
                let (s, feet) = (shelter(&port), landings(&port));
                let clear = |at: f32, half: f32| feet.iter().all(|f| (f - at).abs() > GANGWAY + half);
                assert!(s.posts.iter().all(|p| clear(*p, 0.07) && *p > 0.1 && *p < len), "{:?}, {len} m: a post in a gangway's way", port.kind);
                assert!(s.benches.iter().all(|b| clear(*b, PIER_BENCH)), "{:?}, {len} m: a bench in a gangway's way", port.kind);
                assert!(s.benches.len() >= 2 && s.benches.windows(2).all(|p| p[1] - p[0] > PIER_BENCH * 2.0), "{:?}, {len} m: benches at {:?}", port.kind, s.benches);
                assert!(s.posts.windows(2).all(|p| (1.2..8.0).contains(&(p[1] - p[0]))), "{:?}, {len} m: posts at {:?}", port.kind, s.posts);
                assert!(s.posts.iter().all(|p| *p > s.roof[0] && *p < s.roof[1]));
                let heads: Vec<f32> = bollards(&port).iter().map(|b| (port.pier[1] - Vec2::new(b.x, b.z)).dot(port.seaward)).collect();
                assert!(heads.len() >= 6 && heads.iter().all(|b| clear(*b, 0.34)), "{:?}, {len} m: a bollard in a gangway's way", port.kind);
            }
        }
    }

    /// A dock's lanterns light what is under them, not just themselves: each
    /// is recorded where it hangs, over its pier or the pontoon before it,
    /// and none reaches into a shelter's roof.
    #[test]
    fn a_docks_lanterns_are_recorded() {
        let kinds = [PortKind::FerryTerminal, PortKind::FerryTerminalLarge, PortKind::FishingPortSmall, PortKind::FishingPortLarge, PortKind::MarinaSmall];
        let (w, ids) = river(&kinds);
        let works = crate::terrain::ground_works(&w, &crate::Palette::default(), &crate::lot_ground::TerrainProbe::new(&w), &|| false).unwrap();
        let lamps: Vec<glam::Vec3> = works.iter().flat_map(|g| g.lamps.iter().copied()).collect();
        for id in ids {
            let port = w.ports.port_of(id).unwrap();
            let on = |l: &&glam::Vec3| nd_sim::geom::project_on_segment(Vec2::new(l.x, l.z), port.pier[0], port.pier[1]).1.distance(Vec2::new(l.x, l.z)) < 4.5;
            let near: Vec<f32> = lamps.iter().filter(on).map(|l| l.y - port.deck_height()).collect();
            assert_eq!(near.len(), if port.kind.is_ferry() { 3 } else { 1 }, "{:?}: {near:?}", port.kind);
            let roof = nd_sim::ports::FERRY_SHELTER_ROOF;
            let free = |y: f32| y + crate::surface::LAMP_RADIUS < roof - 0.08 || y - crate::surface::LAMP_RADIUS > roof + 0.08;
            assert!(near.iter().all(|y| (2.2..4.5).contains(y) && (!port.kind.is_ferry() || free(*y))), "{:?}: lanterns {near:?} over the deck", port.kind);
        }
    }

    /// What stands on a pier shares no plane with it or with another thing
    /// there: the two would flicker into each other.
    #[test]
    fn no_two_faces_of_a_dock_lie_in_one_plane() {
        let kinds = [PortKind::FerryTerminal, PortKind::FerryTerminalLarge, PortKind::FishingPortSmall, PortKind::FishingPortLarge, PortKind::MarinaSmall];
        let (w, _) = river(&kinds);
        let mut g = Geometry::default();
        crate::terrain::works::port_docks(&w, &crate::Palette::default(), &mut g, [0.45, 0.44, 0.42]);
        let clashes: Vec<String> = crate::buildings::coplanar_tests::clashes_over(&g, 0.0005).into_iter().map(|c| c.what).collect();
        assert!(g.triangle_count() > 500 && clashes.is_empty(), "{} clashes: {:#?}", clashes.len(), clashes.iter().take(8).collect::<Vec<_>>());
    }

    /// Beside every berth there is a quay to land the catch on, and bollards
    /// near enough for a line from either end.
    #[test]
    fn a_berth_has_its_quay_and_its_bollards() {
        let (w, ids) = river(&[PortKind::FishingPortSmall, PortKind::FishingPortLarge]);
        for id in ids {
            let port = w.ports.port_of(id).unwrap();
            let layout = dock_layout(port, &w.landscape);
            let decks: Vec<(Vec2, Vec2, f32)> = layout.decks.iter().copied().chain([(port.pier[0], port.pier[1], port.kind.pier().1)]).collect();
            let on_deck = |p: Vec2| decks.iter().any(|(a, z, wide)| nd_sim::geom::project_on_segment(p, *a, *z).1.distance(p) < wide * 0.5 + 0.01);
            let bollards = bollards(port);
            assert!(bollards.iter().all(|b| on_deck(Vec2::new(b.x, b.z))), "a bollard off the deck");
            assert!(!layout.boats.is_empty());
            for m in &layout.boats {
                let (edge, into) = quay_beside(port, &w.landscape, m.pos).unwrap();
                assert!((into.length() - 1.0).abs() < 1e-3 && on_deck(edge + into) && !on_deck(edge - into * 0.3), "{:?}: no edge at {edge}", port.kind);
                let off = edge.distance(m.pos);
                assert!((2.5..6.0).contains(&off), "{:?}: the quay is {off:.1} m off the boat at {}", port.kind, m.pos);
                for end in [-6.0f32, 6.0] {
                    let q = m.pos + Vec2::from_angle(m.yaw) * end;
                    let near = bollards.iter().map(|b| Vec2::new(b.x, b.z).distance(q)).fold(f32::MAX, f32::min);
                    assert!(near < 14.0, "{:?}: the nearest bollard is {near:.1} m off", port.kind);
                }
            }
        }
    }
}
