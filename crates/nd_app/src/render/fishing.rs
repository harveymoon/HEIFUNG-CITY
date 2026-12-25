//! [fishing] The fishing fleets (`nd_sim::fishing`): every boat drawn where
//! the sim has it, tied up at its own berth or out on the water, so a boat at
//! sea leaves its berth empty; its wake is the water's (`water_look`).
//!
//! [r46-boats] The boats are built as the district their port stands in
//! builds (`World::dock_livery`), each in a paint of its own, read again only
//! at the berth. Three work each: the skipper at the wheel while it is out,
//! two hands who haul the nets while those are over the side, sit on the way,
//! and mend at the quay by day. The day's catch fills the boxes on deck,
//! which go over to the quay while it unloads; gulls wheel over a boat that
//! hauls or lands. Sampans lie about the quay of a port of junks.

use super::fleet::{wears, Aboard, BoatLook, BoatPart, Hull, Now, Who, Yard, PEOPLE_REACH};
use super::*;
use nd_procgen::hash::hash2;
use nd_procgen::terrain::boats::{Build, Post, Side, FISHING_PAINTS};
use nd_procgen::terrain::{self, boats};
use nd_sim::fishing::{Trawler, TrawlerPhase, NOMINAL_FISH_MIN, UNLOAD_MIN};
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::BuildingId;

/// Gulls about one boat.
const GULLS: usize = 5;

struct Boat {
    look: BoatLook,
    hull: Hull,
    aboard: Aboard,
    /// What it lands, on the quay.
    boxes: Option<Hull>,
    /// The edge of the quay beside its berth, found when it makes fast.
    quay: Option<terrain::QuayEdge>,
    gulls: Vec<Entity>,
}

struct Sampan {
    at: SVec2,
    yaw: f32,
    look: BoatLook,
    /// None: its look is still being made.
    hull: Option<Hull>,
    aboard: Aboard,
    seed: u64,
}

#[derive(Default)]
pub(super) struct FishingRender {
    boats: HashMap<(BuildingId, usize), Boat>,
    /// Those about each port, and what their places were found for.
    sampans: HashMap<BuildingId, (u64, Vec<Sampan>)>,
    gull: Option<Handle<Mesh>>,
}

/// [sc-nature] The trawler gulls' scale: the mesh spans 3.2 m tip to tip
/// and was drawn at 1.6 x (a 5.1 m gull). A herring gull spans 1.25-1.55 m
/// and is 0.55-0.67 m long (RSPB, Cornell All About Birds): 0.45 x.
const GULL_SCALE: f32 = 0.45;

/// A gull: two swept wings in a shallow V, along +x.
fn gull_mesh() -> MeshData {
    let mut m = MeshData::default();
    let white = [0.95, 0.95, 0.93, 1.0];
    m.boxed(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.7, 0.18, 0.2), 0.0, white);
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(0.05, 0.0, s * 0.1), Vec3::new(-0.25, 0.35, s * 1.15), 0.12, white);
        m.beam(Vec3::new(-0.25, 0.35, s * 1.15), Vec3::new(-0.45, 0.2, s * 1.6), 0.08, [0.3, 0.3, 0.32, 1.0]);
    }
    m
}

fn heading(dir: SVec2) -> Quat {
    Quat::from_rotation_y(-dir.y.atan2(dir.x))
}

/// The quarters of a day's catch on a boat's deck, and landed on the quay.
fn catch(t: &Trawler) -> (u8, u8) {
    let quarters = |share: f32| (share * 4.0).ceil().clamp(0.0, 4.0) as u8;
    match t.phase {
        TrawlerPhase::InPort => (0, 0),
        TrawlerPhase::Unloading => {
            let left = t.left as f32 / UNLOAD_MIN as f32;
            (quarters(left), quarters(1.0 - left))
        }
        _ => (quarters(t.fished as f32 / NOMINAL_FISH_MIN), 0),
    }
}

/// Who works a boat now, and where. In port the hands mend by day; at night
/// nobody is aboard.
fn crew(phase: TrawlerPhase, by_day: bool) -> Vec<Who> {
    let skipper = Who::Crew { n: 0, post: Post::Helm, spot: 0 };
    let hands = |post: Post| [1u8, 2].map(|n| Who::Crew { n, post, spot: n - 1 });
    let mut out = Vec::new();
    if phase.at_sea() {
        out.push(skipper);
    }
    match phase {
        TrawlerPhase::Fishing | TrawlerPhase::Hauling | TrawlerPhase::Unloading => out.extend(hands(Post::Haul)),
        TrawlerPhase::Outbound | TrawlerPhase::Inbound => out.extend(hands(Post::Mend)),
        TrawlerPhase::InPort if by_day => out.extend(hands(Post::Mend)),
        TrawlerPhase::InPort => {}
    }
    out
}

/// Which is right of a boat at `p` heading `dir`: is `q`?
fn side_of(p: SVec2, dir: SVec2, q: SVec2) -> Side {
    Side::of((q - p).dot(SVec2::new(-dir.y, dir.x)))
}

fn seed(b: BuildingId, k: u64) -> u64 {
    hash2(slotmap::Key::data(&b).as_ffi(), k)
}

pub(super) fn sync_trawlers(mut yard: Yard, mut st: Local<FishingRender>) {
    let _t = crate::frame_stats::span("sync_trawlers");
    if yard.sim.world.fishing.fleets.is_empty() && st.boats.is_empty() {
        return;
    }
    let air = yard.weather();
    let fresh = yard.sim.full_rebuild;
    let st = &mut *st;
    // Boats come and go with their ports.
    let gone: Vec<(BuildingId, usize)> = st.boats.keys().copied().filter(|(b, k)| fresh || yard.sim.world.fishing.fleets.get(b).is_none_or(|f| *k >= f.boats.len())).collect();
    for key in gone {
        if let Some(b) = st.boats.remove(&key) {
            scrap(&mut yard, b);
        }
    }
    let gull = st.gull.get_or_insert_with(|| yard.meshes.add(shared_mesh(&gull_mesh(), false))).clone();
    let frac = yard.sim.frac();
    let hour = yard.sim.world.clock.hour();
    let by_day = (6..21).contains(&hour);
    let all: Vec<(BuildingId, usize)> = yard.sim.world.fishing.fleets.iter().flat_map(|(b, f)| (0..f.boats.len()).map(|k| (*b, k))).collect();
    for key in all {
        let w = &yard.sim.world;
        let Some(f) = w.fishing.fleets.get(&key.0) else { continue };
        let t = &f.boats[key.1];
        let (p, dir) = f.boat_drawn(key.1, frac);
        let (phase, at_sea) = (t.phase, t.phase.at_sea());
        let was = st.boats.get(&key).map(|b| b.look);
        let look = wears(was, !at_sea, || BoatLook::Fishing(w.dock_livery(key.0), (seed(key.0, t.slot as u64) % FISHING_PAINTS as u64) as u8));
        let (deck, landed) = catch(t);
        let Some(d) = yard.fleet.look(look) else { continue };
        if was != Some(look) {
            if let Some(b) = st.boats.remove(&key) {
                scrap(&mut yard, b);
            }
            let hull = yard.fleet.launch(&mut yard.commands, &yard.mats, &d);
            let gulls = (0..GULLS).map(|_| yard.commands.spawn((Mesh3d(gull.clone()), MeshMaterial3d(yard.mats.surface(Surface::Panel)), NotShadowCaster, Transform::IDENTITY, Visibility::Hidden, BoatPart)).id()).collect();
            st.boats.insert(key, Boat { look, hull, aboard: default(), boxes: None, quay: None, gulls });
        }
        let Some(b) = st.boats.get_mut(&key) else { continue };
        // (A fishery's own jetty is no dock: nothing to tie up to there.)
        let w = &yard.sim.world;
        b.quay = if at_sea { None } else { b.quay.or_else(|| terrain::quay_beside(w.ports.port_of(key.0)?, &w.landscape, p)) };
        let quay = b.quay;
        let now = Now { quay: quay.map(|(q, _)| (key.0, side_of(p, dir, q))), nets: phase.nets_out(), under_way: at_sea, laden: deck };
        // A gentle roll and pitch at sea, less at its berth.
        let ph = key.1 as f32 * 1.7;
        let sway = if at_sea { 1.0 } else { 0.3 };
        let ride = Quat::from_rotation_x(0.035 * sway * (air.time * 0.9 + ph).sin()) * Quat::from_rotation_z(0.02 * sway * (air.time * 0.7 + ph).cos());
        let at = Transform::from_xyz(p.x, WATER_LEVEL, p.y).with_rotation(heading(dir) * ride);
        yard.place(&mut b.hull, &d, at, air, now);
        man(&mut yard, &mut b.aboard, &d.model.places, seed(key.0, 0xB0A7 ^ key.1 as u64), at, air.eye, || crew(phase, by_day), (phase.key(), by_day));
        // The boxes landed, on the quay beside it.
        match quay.filter(|_| landed > 0).and_then(|q| Some((q, yard.fleet.look(BoatLook::Landed)?))) {
            Some(((edge, into), pile)) => {
                let y = yard.sim.world.ports.port_of(key.0).map_or(WATER_LEVEL, |p| p.deck_height());
                let spot = edge + into * 1.5;
                let mut boxes = b.boxes.take().unwrap_or_else(|| yard.fleet.launch(&mut yard.commands, &yard.mats, &pile));
                yard.place(&mut boxes, &pile, Transform::from_xyz(spot.x, y, spot.y).with_rotation(heading(into.perp())), air, Now { laden: landed, ..default() });
                b.boxes = Some(boxes);
            }
            None => {
                if let Some(x) = b.boxes.take() {
                    yard.scrap(&x);
                }
            }
        }
        // Gulls after a boat hauling its nets, or at the quay unloading.
        let gulls = matches!(phase, TrawlerPhase::Hauling | TrawlerPhase::Unloading);
        let stern = p - dir * 7.0;
        for (i, g) in b.gulls.iter().enumerate() {
            let tf = gulls.then(|| {
                let ph = i as f32 * 1.3 + key.1 as f32 * 0.7;
                let r = 6.0 + i as f32 * 1.8;
                let a = air.time * (0.5 + 0.08 * i as f32) * if i % 2 == 0 { 1.0 } else { -1.0 } + ph;
                let off = SVec2::from_angle(a) * r;
                let y = 9.0 + 2.5 * (air.time * 0.6 + ph).sin();
                let to = SVec2::from_angle(a + if i % 2 == 0 { 1.57 } else { -1.57 });
                let flap = 0.6 + 0.5 * (air.time * 7.0 + ph * 3.0).sin().abs();
                Transform::from_xyz(stern.x + off.x, WATER_LEVEL + y, stern.y + off.y).with_rotation(heading(to)).with_scale(Vec3::new(GULL_SCALE, GULL_SCALE * flap, GULL_SCALE))
            });
            yard.set(*g, tf);
        }
    }
    sampans(&mut yard, &mut st.sampans, air, by_day, fresh);
}

fn scrap(yard: &mut Yard, mut b: Boat) {
    yard.clear(&mut b.aboard);
    yard.scrap(&b.hull);
    if let Some(x) = &b.boxes {
        yard.scrap(x);
    }
    for g in b.gulls {
        yard.commands.entity(g).despawn();
    }
}

/// Have a boat's crew aboard while it is within reach of the eye. `key`
/// changes when the crew does.
#[allow(clippy::too_many_arguments)]
fn man(yard: &mut Yard, a: &mut Aboard, places: &[boats::Place], seed: u64, at: Transform, eye: Vec3, crew: impl FnOnce() -> Vec<Who>, key: impl std::hash::Hash) {
    if at.translation.distance(eye) < PEOPLE_REACH + 30.0 {
        yard.seat(a, places, seed, super::ships::hash_of(&key), crew, |_| Vec::new());
        yard.carry(a, places, at);
    } else {
        yard.clear(a);
    }
}

/// The sampans about the ports whose boats are junks, each with whoever
/// lives on it.
fn sampans(yard: &mut Yard, st: &mut HashMap<BuildingId, (u64, Vec<Sampan>)>, air: super::fleet::Weather, by_day: bool, fresh: bool) {
    let w = &yard.sim.world;
    let want: HashMap<BuildingId, u64> = w
        .fishing
        .fleets
        .keys()
        .filter_map(|b| Some((*b, w.ports.port_of(*b)?)))
        .filter(|(b, p)| p.works() && boats::fishing_build(w.dock_livery(*b)) == Build::Junk)
        .map(|(b, p)| (b, super::ships::hash_of(&[p.pier[0].x, p.pier[0].y, p.pier[1].x, p.pier[1].y].map(f32::to_bits))))
        .collect();
    let gone: Vec<BuildingId> = st.iter().filter(|(b, (k, _))| fresh || want.get(*b) != Some(k)).map(|(b, _)| *b).collect();
    for b in gone {
        for mut s in st.remove(&b).map_or(Vec::new(), |x| x.1) {
            yard.clear(&mut s.aboard);
            if let Some(h) = &s.hull {
                yard.scrap(h);
            }
        }
    }
    for (b, key) in want {
        if st.contains_key(&b) {
            continue;
        }
        let w = &yard.sim.world;
        let Some(port) = w.ports.port_of(b) else { continue };
        let spots = terrain::sampan_berths(port, &w.landscape, port.kind.berths() as usize);
        let list = spots
            .into_iter()
            .enumerate()
            .map(|(k, (at, yaw))| {
                let seed = seed(b, 0x5A3 + k as u64);
                Sampan { at, yaw, look: BoatLook::Sampan((seed % 3) as u8), hull: None, aboard: default(), seed }
            })
            .collect();
        st.insert(b, (key, list));
    }
    for (_, list) in st.values_mut() {
        for s in list {
            let Some(d) = yard.fleet.look(s.look) else { continue };
            let hull = s.hull.get_or_insert_with(|| yard.fleet.launch(&mut yard.commands, &yard.mats, &d));
            let ph = (s.seed % 89) as f32;
            let ride = Quat::from_rotation_x(0.030 * (air.time * 1.1 + ph).sin()) * Quat::from_rotation_z(0.016 * (air.time * 0.8 + ph).cos());
            let at = Transform::from_xyz(s.at.x, WATER_LEVEL + 0.02 * (air.time * 0.9 + ph).sin(), s.at.y).with_rotation(heading(SVec2::from_angle(s.yaw)) * ride);
            yard.place(hull, &d, at, air, Now::default());
            man(yard, &mut s.aboard, &d.model.places, s.seed, at, air.eye, || if by_day { vec![Who::Crew { n: 0, post: Post::Mend, spot: 0 }] } else { Vec::new() }, by_day);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hands haul while the nets are out and not otherwise, the skipper
    /// steers at sea, and nobody is on a boat laid up for the night.
    #[test]
    fn a_crew_is_where_its_work_is() {
        let at = |phase, post: Post| crew(phase, true).iter().filter(|w| matches!(w, Who::Crew { post: p, .. } if *p == post)).count();
        for phase in [TrawlerPhase::InPort, TrawlerPhase::Outbound, TrawlerPhase::Fishing, TrawlerPhase::Hauling, TrawlerPhase::Inbound, TrawlerPhase::Unloading] {
            assert_eq!(at(phase, Post::Helm), phase.at_sea() as usize, "{phase:?}");
            assert_eq!(at(phase, Post::Haul), if phase.nets_out() || phase == TrawlerPhase::Unloading { 2 } else { 0 }, "{phase:?}");
            let all = crew(phase, true);
            assert!((2..=3).contains(&all.len()), "{phase:?}: {} aboard", all.len());
        }
        assert!(crew(TrawlerPhase::InPort, false).is_empty());
    }

    /// Every fishing boat has a place for each of its crew's posts.
    #[test]
    fn every_fishing_boat_has_room_for_its_crew() {
        for l in nd_sim::livery::Livery::ALL {
            for paint in 0..FISHING_PAINTS {
                let m = boats::fishing_boat(l, paint);
                for (post, n) in [(Post::Helm, 1), (Post::Haul, 2), (Post::Mend, 2)] {
                    assert!(m.places_for(post).count() >= n, "{l:?} {paint}: {post:?}");
                }
            }
        }
    }

    /// The boxes leave the deck as they pile up on the quay.
    #[test]
    fn the_catch_goes_from_the_deck_to_the_quay() {
        let boat = |phase, left, fished| Trawler { phase, left, fished, ..default() };
        assert_eq!(catch(&boat(TrawlerPhase::InPort, 0, 400)), (0, 0));
        assert_eq!(catch(&boat(TrawlerPhase::Fishing, 0, 0)), (0, 0));
        assert_eq!(catch(&boat(TrawlerPhase::Inbound, 0, NOMINAL_FISH_MIN as u32)), (4, 0));
        let mut before = (4, 0);
        for left in (0..=UNLOAD_MIN).rev() {
            let (deck, quay) = catch(&boat(TrawlerPhase::Unloading, left, 400));
            assert!(deck <= before.0 && quay >= before.1, "{left}: {deck} {quay}");
            before = (deck, quay);
        }
        assert_eq!(before, (0, 4));
    }
}
