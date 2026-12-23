//! [r45-crowd] Where those stand who wait for a boat or a bus or are out at a
//! shop's door for lunch: places the sim leaves to the drawing (it keeps who
//! waits, for what and since when), read by the renderer and by the crowd
//! probe alike.

use crate::citizens::CitizenId;
use crate::hash::FastMap;
use crate::{Activity, BuildingId, Vec2, World};

/// Where each of some people stands, and which way they face.
pub type Spots = FastMap<CitizenId, (Vec2, f32)>;

/// [r25-viewdeck] (PT30-4, Harvey: "people waiting on the docks") Where
/// the riders waiting on a ferry pier are drawn: in a queue for the
/// gangway, in the order they came (the sim's `since`), two abreast along
/// the boat's side of the deck from the pier head back towards the land
/// (a second double file beside it when it reaches the root), facing the
/// boat's end; in the rain the first of them stand under the shelter
/// (`ports::FERRY_SHELTER`) and the queue starts behind it. How many wait
/// and when they board are the sim's (they leave the deck when the boat
/// is in); only the places on the deck are drawn here.
pub fn ferry_queue_spots(w: &World) -> Spots {
    let mut out = Spots::default();
    let mut by_pier: std::collections::BTreeMap<BuildingId, Vec<(u64, CitizenId)>> = std::collections::BTreeMap::new();
    if w.ports.ports.values().any(|p| p.kind.is_ferry()) {
        for (id, c) in w.citizens.iter() {
            let (Activity::Waiting { at }, Some(t)) = (&c.activity, c.transit.as_ref()) else { continue };
            let crate::transit::TransitLeg::Ferry { board, .. } = t.leg else { continue };
            // On the pier (an older save's riders in the water beside it are
            // moved onto the deck by the sim on load: `riders_onto_the_deck`).
            if w.ports.port_of(board).is_some_and(|p| p.on_pier(*at)) {
                by_pier.entry(board).or_default().push((t.since, id));
            }
        }
    }
    let rain = w.weather.precip_intensity().is_some();
    for (b, mut riders) in by_pier {
        let Some(port) = w.ports.port_of(b) else { continue };
        riders.sort();
        let [root, tip] = port.pier;
        let len = root.distance(tip);
        let along = (tip - root).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let width = port.kind.pier().1;
        let boat = if (port.berth - root).dot(across) >= 0.0 { 1.0 } else { -1.0 };
        let heading = along.y.atan2(along.x);
        let mut k = 0usize;
        // Under the shelter first, in the rain: rows across its width.
        if rain {
            let [s0, s1] = crate::ports::FERRY_SHELTER;
            let (rows, cols) = (((len * (s1 - s0)) / QUEUE_STEP) as usize, ((width - 1.6) / 0.6).max(1.0) as usize);
            for r in 0..rows {
                for col in 0..cols {
                    let Some(&(_, id)) = riders.get(k) else { break };
                    let p = root + along * (len * s1 - 0.4 - r as f32 * QUEUE_STEP) + across * ((col as f32 + 0.5) / cols as f32 - 0.5) * (width - 1.6);
                    out.insert(id, (p, heading));
                    k += 1;
                }
            }
        }
        // The queue: two abreast from the head back to the root.
        let head = len - 2.0 - if rain { len * (1.0 - crate::ports::FERRY_SHELTER[0]) - 2.0 } else { 0.0 };
        let per_file = ((head - 1.0) / QUEUE_STEP).max(4.0) as usize;
        for (n, &(since, id)) in riders.iter().enumerate().skip(k) {
            let (at, lane) = queue_place(n - k, head, per_file, width);
            let jit = ((crate::hash::mix(since, n as u64) & 0xFF) as f32 / 255.0 - 0.5) * 0.12;
            let p = root + along * (at + jit) + across * boat * lane;
            out.insert(id, (p, heading));
        }
    }
    out
}

/// [r42-transit] Where the riders waiting for a bus are drawn: on the sidewalk
/// at the stop, in the order they came, under the shelter and then in a line
/// back along the curb behind it, facing where the bus comes from. (They all
/// stood on the stop itself, which is the point at the curb a bus pulls up
/// to: thirty people in the road, on top of each other.) Who waits and who
/// boards is the sim's.
pub fn bus_stop_spots(w: &World) -> Spots {
    // By where the stop is: lines that share one share its line of people.
    let mut by_stop: std::collections::BTreeMap<(u32, u32), (crate::transit::BusStop, Vec<(u64, CitizenId)>)> = std::collections::BTreeMap::new();
    if !w.transit.routes.is_empty() {
        for (id, c) in w.citizens.iter() {
            let (Activity::Waiting { .. }, Some(t)) = (&c.activity, c.transit.as_ref()) else { continue };
            let crate::transit::TransitLeg::Bus { route, board, .. } = t.leg else { continue };
            let Some(stop) = w.transit.routes.get(route).and_then(|r| r.stops.get(board)) else { continue };
            if c.pos.distance(stop.pos) < 6.0 {
                by_stop.entry((stop.pos.x.to_bits(), stop.pos.y.to_bits())).or_insert_with(|| (*stop, Vec::new())).1.push((t.since, id));
            }
        }
    }
    let mut out = Spots::default();
    for (stop, mut riders) in by_stop.into_values() {
        if w.roads.try_segment(stop.segment).is_none_or(|s| !s.alive) {
            continue;
        }
        let (a, b) = w.roads.segment_points(stop.segment);
        let (_, mid) = crate::roads::project_on_segment(stop.pos, a, b);
        let away = (stop.pos - mid).normalize_or_zero();
        // The way the bus comes from: traffic keeps right.
        let back = Vec2::new(-away.y, away.x);
        riders.sort();
        for (k, &(since, id)) in riders.iter().enumerate() {
            let (along, off) = stop_place(k);
            let jit = |salt: u64| (crate::hash::mix(since ^ k as u64, salt) & 0xFF) as f32 / 255.0 - 0.5;
            let p = stop.pos + back * (along + 0.22 * jit(1)) + away * (off + 0.16 * jit(2));
            let look = back.rotate(Vec2::from_angle(1.1 * jit(3)));
            out.insert(id, (p, look.y.atan2(look.x)));
        }
    }
    out
}

/// [r19-feat2] Places round a shop door for those out to lunch there:
/// across the door and out from it (m), so a few stand in a small knot,
/// none on another's spot.
const LUNCH_SLOTS: [(f32, f32); 8] = [(0.0, 0.9), (0.9, 0.8), (-0.9, 0.8), (0.45, 1.7), (-0.45, 1.7), (1.5, 1.5), (-1.5, 1.5), (0.0, 2.5)];

/// [r19-feat2] Where the workers out on a lunch break are drawn, and which
/// way they face: in a knot at the door of the shop they are at, facing
/// it. A shop let in a bigger building (a tenant) stands under its own
/// sign on the facade, not at the building's main door: the sim puts
/// them at the lot's entrance, which a tenant shares with its host (a
/// bakery in the ground floor of an office block drew its customers at
/// the office door). A shop of its own: a few steps in from the lot's
/// entrance, as before. Drawing only; the sim is untouched.
///
/// `door`: the door drawn for a building's unit (where it is, the way out),
/// if it is drawn.
pub fn lunch_spots(w: &World, door: &dyn Fn(BuildingId, usize) -> Option<(Vec2, Vec2)>) -> Spots {
    let mut out = Spots::default();
    let lo = &w.economy.market.lunch_out;
    if lo.is_empty() {
        return out;
    }
    let mut by_shop: std::collections::BTreeMap<BuildingId, Vec<CitizenId>> = std::collections::BTreeMap::new();
    for &(id, shop) in lo {
        if w.citizens.get(id).is_some_and(|c| c.inside.is_none() && matches!(c.activity, Activity::Visiting(b) if b == shop)) {
            by_shop.entry(shop).or_default().push(id);
        }
    }
    for (shop, mut ids) in by_shop {
        let host = w.host_of(shop);
        let me = if host == shop { crate::buildings::Occupant::Main } else { crate::buildings::Occupant::Tenant(shop) };
        let unit = w.buildings.get(host).and_then(|b| b.units.iter().position(|u| u.shopfront && u.occupant == me));
        let Some((at, way_out)) = unit.and_then(|u| door(host, u)).or_else(|| {
            w.building_lot(shop).map(|l| {
                let o = l.front_dir.normalize_or_zero();
                (l.entrance() - o * 3.2, o)
            })
        }) else {
            continue;
        };
        let side = Vec2::new(-way_out.y, way_out.x);
        ids.sort();
        let mut taken = [false; LUNCH_SLOTS.len()];
        for (n, id) in ids.into_iter().enumerate() {
            let Some(c) = w.citizens.get(id) else { continue };
            let h = crate::hash::mix(c.seed, 0x4C55_4E43);
            let start = (h % LUNCH_SLOTS.len() as u64) as usize;
            let k = (0..LUNCH_SLOTS.len()).map(|i| (start + i) % LUNCH_SLOTS.len()).find(|k| !taken[*k]);
            let (s, d) = match k {
                Some(k) => {
                    taken[k] = true;
                    LUNCH_SLOTS[k]
                }
                // More than the slots: a second ring further out.
                None => (((n % 5) as f32 - 2.0) * 0.8, 3.2),
            };
            // A hand's width either way, so the knot is not a grid.
            let jit = |b: u64| (((h >> b) & 0xFF) as f32 / 255.0 - 0.5) * 0.25;
            let p = at + way_out * (d + jit(8)) + side * (s + jit(16));
            let face = (at - p).normalize_or_zero();
            out.insert(id, (p, face.y.atan2(face.x)));
        }
    }
    out
}

/// [r42-transit] The `k`th place at a bus stop: meters back from its pole
/// along the curb, and out from the stop point at the curb (the sidewalk is
/// 1.4 to 4.6 m out). Twelve in two files in front of the shelter's bench,
/// the rest four abreast behind it.
pub fn stop_place(k: usize) -> (f32, f32) {
    const STEP: f32 = 0.66;
    if k < 12 {
        return (0.1 + (k / 2) as f32 * STEP, 1.75 + (k % 2) as f32 * 0.62);
    }
    let k = k - 12;
    (5.0 + (k / 4) as f32 * STEP, 1.8 + (k % 4) as f32 * 0.66)
}

/// [r25-viewdeck] The `i`th place in a ferry pier's queue (after any under
/// the shelter): how far along the pier from its root (m; below zero is
/// back on the land behind it) and how far across from its middle towards
/// the boat's side. Two abreast from `head` back to the root, `per_file`
/// rows a file, then a second double file beside it, as many files as fit
/// across a `width` m deck ([`queue_files`]); past those the queue runs on
/// back off the pier's root onto the forecourt in rows across the same
/// files, so a long wait at a big terminal never stands two on one spot.
pub fn queue_place(i: usize, head: f32, per_file: usize, width: f32) -> (f32, f32) {
    let files = queue_files(width);
    let lane = |file: usize, side: usize| width * 0.5 - 1.33 - file as f32 * 1.4 - if side == 0 { 0.0 } else { 0.62 };
    let on_deck = per_file * 2 * files;
    if i < on_deck {
        let (file, rest) = (i / (per_file * 2), i % (per_file * 2));
        return (head - (rest / 2) as f32 * QUEUE_STEP, lane(file, rest % 2));
    }
    let j = i - on_deck;
    let across = files * 2;
    let (row, slot) = (j / across, j % across);
    (-1.0 - row as f32 * QUEUE_STEP, lane(slot / 2, slot % 2))
}

/// [r25-viewdeck] How many double files of a queue fit across a pier's
/// deck `width` m wide, a metre clear of each edge.
pub fn queue_files(width: f32) -> usize {
    (((width - 2.95) / 1.4).floor() as i64 + 1).max(1) as usize
}

/// [r25-viewdeck] Metres between two people in a queue, front to back.
pub const QUEUE_STEP: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::*;

    /// [r25-viewdeck] (review) A long wait at a big terminal (a 380-place
    /// car ferry on a 12 m deck, a 30 m small pier) never stands two
    /// riders on one spot: the files stop at the deck's far edge and the
    /// rest queue back onto the forecourt.
    #[test]
    fn a_long_ferry_queue_never_stacks_people() {
        for (len, width) in [(30.0f32, 6.0f32), (44.0, 12.0)] {
            let head = len - 2.0;
            let per_file = ((head - 1.0) / QUEUE_STEP) as usize;
            let places: Vec<(f32, f32)> = (0..1200).map(|i| queue_place(i, head, per_file, width)).collect();
            for (i, a) in places.iter().enumerate() {
                assert!(a.1.abs() <= width * 0.5 - 0.9, "{i}: {:.2} across a {width} m deck", a.1);
                assert!(a.0 <= head + 0.01, "{i}: past the head");
                for b in &places[..i] {
                    assert!((a.0 - b.0).abs() > 0.3 || (a.1 - b.1).abs() > 0.3, "{i} on another's spot: {a:?} {b:?}");
                }
            }
            let on_deck = places.iter().filter(|p| p.0 >= 0.0).count();
            assert_eq!(on_deck, per_file * 2 * queue_files(width));
        }
        assert_eq!(queue_files(6.0), 3);
    }

    /// [r42-transit] Riders at a bus stop stand on the sidewalk (1.4 to 4.6 m
    /// out from the stop point), clear of the road and of each other.
    #[test]
    fn a_crowd_at_a_bus_stop_stands_on_the_sidewalk() {
        let places: Vec<(f32, f32)> = (0..90).map(stop_place).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(a.1 > 1.6 && a.1 < 1.4 + crate::zoning::SIDEWALK - 0.4 && a.0 > 0.0 && a.0 < 20.0, "{i}: {a:?}");
            assert!(places[..i].iter().all(|b| (a.0 - b.0).abs() > 0.5 || (a.1 - b.1).abs() > 0.5), "{i} on another's spot: {a:?}");
        }
    }
}
