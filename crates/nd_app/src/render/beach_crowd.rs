//! [r31-island] (PT31-6) The hour's beach crowd drawn with today's figure.
//!
//! A beach's crowd is the sim's own people on the sand (drawn by
//! `sync_citizens` as themselves, sitting on their towels) and the rest of
//! the hour's reckoning (`BeachState::visitors`: residents and visitors who
//! are not walked by the sim). That rest used to be baked into the beach's
//! mesh as three boxes per bather; a real citizen sitting on the same towel
//! sat inside one ("weird blocky human looking forms on the beaches",
//! Harvey's flag PT31-6). Now the procgen beach has towels, umbrellas and
//! loungers only, and this has the rest of the crowd drawn as people
//! (`stand_ins`): in swimwear, lying on their backs or sitting up, on the
//! towel spots nobody real holds. By day only: after dusk the sand empties
//! (`nd_sim::shore::beach_dark`).

use super::stand_ins::{self, Someone};
use super::*;
use nd_procgen::buildings::shore::{shore_look, spread_at, Spread, LOUNGER_TOP};
use nd_procgen::people::{person_key, Duty, PersonKey, Stance};
use nd_sim::world::benches::seat_key;

/// A towel spot this near a real sitter's seat is theirs.
const TAKEN: f32 = 1.4;
/// Most stand-ins on one lot of sand.
const MAX_PER_LOT: usize = 400;

/// One stand-in: where, which way, lying or sitting, and the figure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bather {
    pub at: SVec2,
    /// Unit direction from the feet to the head (lying) or the way they
    /// face (sitting).
    pub dir: SVec2,
    pub lying: bool,
    /// How high what they lie on is: a lounger, or the sand.
    pub up: f32,
    pub key: PersonKey,
    pub stature: f32,
    pub seed: u64,
}

/// The stand-ins for one lot of sand: `n` of them on the towel `spots`
/// (centre, yaw) in hash order, none on a spot within [`TAKEN`] of a real
/// sitter's seat, nor where the towel is `packed` away (quarters of them); in the
/// `wet` nobody has a lounger (`spread_at`).
/// Pure, for the test.
pub(super) fn bathers_on(spots: &[(SVec2, f32)], taken: &[SVec2], (packed, wet): (u8, bool), n: usize, seed: u64, sea: SVec2) -> Vec<Bather> {
    let order = nd_sim::shore::towel_order(spots.len(), seed);
    let mut out = Vec::new();
    for i in order.into_iter().take(nd_sim::shore::towels_out(spots.len(), packed)) {
        if out.len() >= n.min(MAX_PER_LOT) {
            break;
        }
        let (p, yaw) = spots[i];
        if taken.iter().any(|t| t.distance(p) < TAKEN) {
            continue;
        }
        let h = nd_procgen::hash::hash2(seed ^ 0xBEAC_4B0D, i as u64);
        let age = 16 + (h % 50) as u8;
        let class = nd_sim::Tier::ALL[((h >> 8) % 3) as usize];
        let look = nd_sim::looks::Appearance::of_seed(h, age, class);
        let lounger = spread_at(p, wet).0 == Spread::Lounger;
        let lying = lounger || (h >> 16) % 5 < 3;
        let key = PersonKey { duty: Duty::Swim, stance: if lying { Stance::Lie } else { Stance::Ground }, ..person_key(&look, age, class, false) };
        // The towel runs along `along`; the old figure's head lay at its
        // back end (`p - along`). Sitting up, they look out to sea.
        let along = SVec2::new(yaw.cos(), yaw.sin());
        let dir = if lying { -along } else if sea != SVec2::ZERO { sea } else { along };
        out.push(Bather { at: p, dir, lying, up: if lounger { LOUNGER_TOP } else { 0.0 }, key, stature: look.stature(age), seed: h });
    }
    out
}

/// The figure's pose: on their back along `dir` (the hips at the towel's
/// middle, face up) or sitting up facing `dir`.
pub(super) fn bather_transform(b: &Bather, ground: f32) -> Transform {
    // The figures face local +X; one on their back has the feet that way.
    let ahead = if b.lying { -b.dir } else { b.dir };
    Transform { translation: Vec3::new(b.at.x, ground + b.up + 0.03, b.at.y), rotation: Quat::from_rotation_y(-ahead.y.atan2(ahead.x)), scale: Vec3::splat(b.stature) }
}

/// [r45-people] Those of the sim's people whose seat on a beach by day is a
/// lounger (the middle one of a spot's three seats), and how high its top is.
pub(super) fn on_loungers(w: &nd_sim::World) -> Vec<(CitizenId, f32)> {
    // (In the rain there are none: `spread_at`.)
    if w.weather.rain.cue.is_some() {
        return Vec::new();
    }
    let on = |(key, seat): (&nd_sim::world::benches::SeatKey, &nd_sim::world::benches::Seat)| {
        let nd_sim::Activity::Sitting { park, at } = w.citizens.get(seat.who)?.activity else { return None };
        let b = w.buildings.get(park)?;
        let lot = w.lots.get(b.lot)?;
        let there = seat.bench == *key && seat_key(at) == *key && lot.shore.beach && spread_at(at, false).0 == Spread::Lounger;
        there.then(|| (seat.who, w.lot_pad(b.lot) + LOUNGER_TOP + 0.02))
    };
    w.seats.taken.iter().filter_map(on).collect()
}

pub(super) fn sync_beach_crowd(mut commands: Commands, sim: Res<Sim>, time: Res<Time>, mut state: Local<(Option<u64>, f32, u64)>, mut pool: Local<Vec<Entity>>, mut q: Query<(&mut Someone, &mut Transform)>) {
    let _t = crate::frame_stats::span("sync_beach_crowd");
    let w = &sim.world;
    if sim.full_rebuild {
        for e in pool.drain(..) {
            commands.entity(e).despawn();
        }
        state.0 = None;
    }
    // What the crowds are: each beach's drawn state (crowd, night, shut).
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for (b, s) in &w.shore.beaches {
            (b, s.shown, s.visitors, s.swimmers, s.people_here).hash(&mut h);
        }
        (people::plain(), sim.generation).hash(&mut h);
        h.finish()
    };
    // Real sitters come and go between the hours: look again now and then.
    state.1 += time.delta_secs();
    let recheck = state.1 > 2.0 && state.2 != w.changes();
    if state.0 == Some(key) && !recheck {
        return;
    }
    state.0 = Some(key);
    state.1 = 0.0;
    state.2 = w.changes();
    let mut out: Vec<(Someone, Transform)> = Vec::new();
    if !people::plain() && !w.shore.beaches.is_empty() {
        // The sim's own people sitting on each beach's sand.
        let mut seats: HashMap<BuildingId, Vec<SVec2>> = HashMap::new();
        for c in w.citizens.values() {
            if let nd_sim::Activity::Sitting { park, at } = c.activity {
                if w.buildings.get(park).and_then(|b| w.lots.get(b.lot)).is_some_and(|l| l.shore.beach) {
                    seats.entry(park).or_default().push(at);
                }
            }
        }
        let none: Vec<SVec2> = Vec::new();
        // [r33-fixes] (r31 review (r)) The beaches' own buildings (each
        // anchor and its members), not every building in the city.
        let mut on_sand: Vec<BuildingId> = w.shore.beaches.iter().flat_map(|(a, s)| std::iter::once(*a).chain(s.members.iter().copied())).collect();
        on_sand.sort();
        on_sand.dedup();
        for bid in on_sand {
            let Some(b) = w.buildings.get(bid) else { continue };
            let Some(lot) = w.lots.get(b.lot) else { continue };
            if !lot.shore.beach {
                continue;
            }
            let Some(look) = shore_look(w, bid).and_then(|l| l.beach) else { continue };
            if look.closed || look.bathers == 0 {
                continue;
            }
            let Some(park) = lot.park.as_ref() else { continue };
            let ground = w.lot_pad(b.lot);
            for bather in bathers_on(&park.benches, seats.get(&bid).unwrap_or(&none), (look.packed, look.wet), look.bathers as usize, b.seed, lot.shore.seaward) {
                out.push((Someone::new(bather.key, bather.stature, bather.seed), bather_transform(&bather, ground)));
            }
        }
    }
    stand_ins::keep(&mut commands, &mut pool, &mut q, &out, || ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn towels() -> Vec<(SVec2, f32)> {
        (0..40).map(|i| (SVec2::new((i % 8) as f32 * 4.0, (i / 8) as f32 * 4.0), 0.3)).collect()
    }

    /// As many as asked (up to the free towels), none on a real sitter's
    /// towel, the same every time, in swimwear.
    #[test]
    fn stand_ins_keep_off_the_real_sitters_towels() {
        let spots = towels();
        let taken = vec![spots[3].0, spots[17].0 + SVec2::new(0.3, -0.2)];
        let a = bathers_on(&spots, &taken, (0, false), 25, 9, SVec2::Y);
        assert_eq!(a.len(), 25);
        assert_eq!(a, bathers_on(&spots, &taken, (0, false), 25, 9, SVec2::Y));
        for b in &a {
            assert!(taken.iter().all(|t| t.distance(b.at) >= TAKEN), "a stand-in on a real sitter's towel at {}", b.at);
            assert_eq!(b.key.duty, Duty::Swim);
        }
        // Never more than the free towels.
        assert_eq!(bathers_on(&spots, &taken, (0, false), 500, 9, SVec2::Y).len(), spots.len() - 2);
        // [r45-crowd] In a drizzle only where a towel is still out.
        assert_eq!(bathers_on(&spots, &[], (3, true), 500, 9, SVec2::Y).len(), spots.len() / 4);
        assert!(a.iter().any(|b| b.lying) && a.iter().any(|b| !b.lying));
        // Whoever has a lounger lies on it: nobody while it rains, and after it
        // again, though half of the sand is still packed away.
        assert!(bathers_on(&spots, &[], (2, true), 500, 9, SVec2::Y).iter().all(|b| b.up == 0.0));
        assert!(bathers_on(&spots, &[], (2, false), 500, 9, SVec2::Y).iter().any(|b| b.up > 0.0));
        assert!(a.iter().any(|b| b.up > 0.0) && a.iter().all(|b| (b.up > 0.0) == (spread_at(b.at, false).0 == Spread::Lounger) && (b.lying || b.up == 0.0)));
    }

    /// Lying: on their back (the face up), the head toward `dir`, the middle of
    /// the body over the towel's.
    #[test]
    fn a_lying_bather_is_on_their_back_along_the_towel() {
        let spots = towels();
        let b = bathers_on(&spots, &[], (0, false), 40, 3, SVec2::Y).into_iter().find(|b| b.lying && b.up == 0.0).expect("someone lying");
        let t = bather_transform(&b, 2.0);
        let m = nd_procgen::people::person_mesh(&b.key);
        let p: Vec<Vec3> = m.positions.iter().map(|p| t.transform_point(Vec3::from(*p))).collect();
        let along = |p: &Vec3| (SVec2::new(p.x, p.z) - b.at).dot(b.dir);
        let (feet, head) = p.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(along(p)), hi.max(along(p))));
        assert!((feet + head).abs() < 0.25 && head - feet > 1.4 * b.stature, "from {feet} to {head}");
        let (lo, hi) = p.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        assert!((1.95..2.1).contains(&lo) && hi < 2.75, "from {lo} to {hi} up");
        // The face up: whatever is highest at the head's end is skin.
        let crown = m.positions.iter().zip(&m.colors).filter(|(q, _)| along(&t.transform_point(Vec3::from(**q))) > head - 0.22 * b.stature).max_by(|x, y| x.0[1].total_cmp(&y.0[1])).map(|x| *x.1);
        assert!(crown.is_some_and(|c| c[0] > c[2]), "{crown:?}");
    }
}
