//! [economy] Waterfront docks: moorings, pontoon layouts, the boats at a
//! marina's berths (their meshes are `boats`'), and the homes' own jetties.

use super::boats::{boat_look_mesh, BoatLook, SUPERYACHT};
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

/// The heads of the bollards along both edges of a dock's pier, and along a
/// fishing port's quay (world space): what the boats alongside are made fast
/// to.
pub fn bollards(port: &nd_sim::ports::Port) -> Vec<glam::Vec3> {
    let (_, width) = port.kind.pier();
    let [root, tip] = port.pier;
    let y = port.deck_height() + 0.6;
    let mut out = Vec::new();
    let mut along = |a: Vec2, b: Vec2, first: f32, step: f32| {
        let d = (b - a).normalize_or_zero();
        let across = Vec2::new(-d.y, d.x) * (width * 0.5 - 0.5);
        for k in 0..=((a.distance(b) - first) / step) as i32 {
            let p = a + d * (first + k as f32 * step);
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
/// the pier and behind the arms of its head, afloat and clear of the fishing
/// boats' berths. Position and the bow's heading (radians).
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
