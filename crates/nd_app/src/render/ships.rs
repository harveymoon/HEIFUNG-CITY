//! The freighters and ferries on their ways (`nd_sim::ports::Ship`).
//!
//! [r46-boats] A ferry looks like the district its line's first terminal
//! stands in (`World::ship_livery`), and is read again only while it lies at
//! a pier: a district painted over, or another look picked on the terminal's
//! card, changes the boats at their next call and none in open water. Aboard
//! are those the sim has on it: residents on a trip of their own by name
//! (`Ship::riders`), those coming back from a day out and the visitors on
//! their way in, and as many more as it counts.

use super::fleet::{wears, Aboard, BoatLook, Hull, Now, Who, Yard, PEOPLE_REACH};
use super::*;
use nd_procgen::terrain::boats::{self, Post, Side};
use nd_sim::livery::Livery;
use nd_sim::ports::{Port, Ship, ShipId, ShipKind};

/// A drawn freighter or ferry (its root and its parts).
#[derive(Component)]
pub(super) struct ShipTag;

/// [r8] A real box on a freighter's deck.
#[derive(Component, Clone)]
pub(super) struct ShipBoxTag;

struct Ferry {
    look: BoatLook,
    hull: Hull,
    aboard: Aboard,
    /// The cars on its deck, and what was asked for.
    cars: (u64, Vec<Entity>),
}

/// The cars on a ferry's deck stand there within this of the eye, and are
/// gone a little past it.
const CARS_REACH: f32 = 1000.0;
/// Between the bumpers of two cars on the deck.
const BUMPERS: f32 = 0.7;

#[derive(Resource, Default)]
pub(super) struct ShipRender {
    ferries: HashMap<ShipId, Ferry>,
    freighters: HashMap<ShipId, (Entity, ())>,
    freighter: Option<[Handle<Mesh>; 2]>,
}

/// The side of a boat at `p` heading `dir` its pier is on.
fn pier_side(port: &Port, p: SVec2, dir: SVec2) -> Side {
    Side::of(((port.pier[0] + port.pier[1]) * 0.5 - p).dot(SVec2::new(-dir.y, dir.x)))
}

fn heading(dir: SVec2) -> Quat {
    Quat::from_rotation_y(-dir.y.atan2(dir.x))
}

fn seed(id: ShipId) -> u64 {
    slotmap::Key::data(&id).as_ffi()
}

fn look(kind: ShipKind, l: Livery) -> BoatLook {
    if kind == ShipKind::CarFerry { BoatLook::CarFerry(l) } else { BoatLook::Ferry(l) }
}

/// Who is aboard: by name whom the sim knows, then the rest it counts.
fn passengers(w: &World, s: &Ship) -> Vec<Who> {
    let mut named: Vec<Who> = s.riders.iter().map(|c| Who::Citizen(*c)).collect();
    // Coming back from a town off the map: they get off at this pier.
    if next_in(&w.ports.ships, s) {
        named.extend(w.ferry_coming_home(s.port).map(Who::Citizen));
        named.extend(w.ferry_visitors(s.port).map(Who::Visitor));
    }
    aboard(named, s.passengers)
}

/// `s` is the next boat in at its terminal from a town off the map: all the
/// sim knows to be on their way there are aboard it, and nobody on the one
/// behind it (they sat in both).
fn next_in(ships: &slotmap::SlotMap<ShipId, Ship>, s: &Ship) -> bool {
    let back = |o: &Ship| o.port == s.port && o.remote.is_some() && !o.home && o.s > o.berth_s;
    let to_go = |o: &Ship| nd_sim::geom::path_length(&o.path) - o.s;
    back(s) && !ships.values().any(|o| back(o) && to_go(o) < to_go(s))
}

/// `counted` people, those known by name among them.
fn aboard(named: Vec<Who>, counted: u32) -> Vec<Who> {
    let strangers = (counted as usize).saturating_sub(named.len()) as u32;
    named.into_iter().chain((0..strangers).map(Who::Passenger)).collect()
}

/// What stands on its car deck: first those the sim knows (emergency units
/// and islanders' own cars, the trucks for the islands), then as many more
/// as it counts.
fn cars(w: &World, id: ShipId, s: &Ship) -> Vec<(nd_sim::VehicleModel, Option<nd_sim::VehicleId>)> {
    use nd_sim::ports::Crossing;
    let mut out: Vec<_> = w
        .ports
        .car_queue
        .iter()
        .filter(|q| q.aboard && q.ship == Some(id))
        .filter_map(|q| match q.who {
            Crossing::Resident { car, .. } => w.vehicles.cars.get(car).map(|c| (nd_procgen::vehicles::standing(&c.model), Some(car))),
            Crossing::Unit { unit, .. } => w.services.units.get(unit).map(|u| (unit_model(u.kind), None)),
        })
        .collect();
    out.extend(s.cargo.iter().map(|c| (super::ferry_lanes::truck(w, c), None)));
    for n in out.len()..s.cars as usize {
        let of = nd_procgen::hash::hash2(seed(id), 0xCA2 + n as u64);
        let m = nd_sim::VehicleModel::fallback(of, 60.0 + (of >> 8 & 0xff) as f32, 25 + (of >> 16 & 31) as u8);
        out.push((nd_procgen::vehicles::standing(&m), None));
    }
    out
}

/// Where cars of these lengths stand in the lanes of a deck, each in the lane
/// with the most room left behind those before it (None: the deck is full).
fn parked(lanes: &[[Vec3; 2]], lengths: impl Iterator<Item = f32>) -> Vec<Option<Vec3>> {
    let mut used = vec![0.0f32; lanes.len()];
    lengths
        .map(|len| {
            let (k, _) = lanes.iter().enumerate().map(|(k, [a, z])| (k, a.distance(*z) - used[k])).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
            let [a, z] = lanes[k];
            if used[k] + len > a.distance(z) {
                return None;
            }
            let at = a + (z - a).normalize_or_zero() * (used[k] + len * 0.5);
            used[k] += len + BUMPERS;
            Some(at)
        })
        .collect()
}

pub(super) fn sync_ferries(mut yard: Yard, mut st: ResMut<ShipRender>) {
    let _t = crate::frame_stats::span("sync_ferries");
    let w = &yard.sim.world;
    if st.ferries.is_empty() && !w.ports.ships.values().any(|s| s.kind.is_ferry()) {
        return;
    }
    let air = yard.weather();
    let f = yard.sim.frac();
    let mut drawn = std::mem::take(&mut st.ferries);
    let fresh = yard.sim.full_rebuild;
    let gone: Vec<ShipId> = drawn.keys().copied().filter(|id| fresh || yard.sim.world.ports.ships.get(*id).is_none_or(|s| !s.kind.is_ferry())).collect();
    for id in gone {
        if let Some(mut b) = drawn.remove(&id) {
            yard.clear(&mut b.aboard);
            yard.scrap(&b.hull);
        }
    }
    let ids: Vec<ShipId> = yard.sim.world.ports.ships.iter().filter(|(_, s)| s.kind.is_ferry()).map(|(id, _)| id).collect();
    for id in ids {
        let w = &yard.sim.world;
        let Some(s) = w.ports.ships.get(id) else { continue };
        let pier = s.at_pier();
        let (p, dir) = s.drawn(f);
        let side = pier.and_then(|b| w.ports.port_of(b)).map(|port| pier_side(port, p, dir));
        let was = drawn.get(&id).map(|b| b.look);
        let now = wears(was, pier.is_some(), || look(s.kind, w.ship_livery(s)));
        let (kind, passengers_now, dwell) = (s.kind, s.passengers, pier.is_some());
        let key = hash_of(&(passengers_now, &s.riders, dwell, side, s.s > s.berth_s));
        let Some(d) = yard.fleet.look(now) else { continue };
        if was != Some(now) {
            if let Some(mut b) = drawn.remove(&id) {
                yard.clear(&mut b.aboard);
                yard.scrap(&b.hull);
            }
            let hull = yard.fleet.launch(&mut yard.commands, &yard.mats, &d);
            drawn.insert(id, Ferry { look: now, hull, aboard: default(), cars: (0, Vec::new()) });
        }
        let Some(b) = drawn.get_mut(&id) else { continue };
        // It rides a little on the water, less at its pier.
        let big = if kind == ShipKind::CarFerry { 0.35 } else { 1.0 };
        let sway = big * if dwell { 0.2 } else { 1.0 };
        let ph = (seed(id) % 61) as f32;
        let ride = Quat::from_rotation_x(0.013 * sway * (air.time * 0.62 + ph).sin()) * Quat::from_rotation_z(0.005 * sway * (air.time * 0.47 + ph).cos());
        let at = Transform::from_xyz(p.x, nd_sim::landscape::WATER_LEVEL + 0.03 * sway * (air.time * 0.55 + ph).sin(), p.y).with_rotation(heading(dir) * ride);
        yard.place(&mut b.hull, &d, at, air, Now { quay: pier.zip(side), under_way: pier.is_none(), ..default() });
        if at.translation.distance(air.eye) < PEOPLE_REACH + 30.0 {
            let crew = || [Some(Post::Helm), side.map(Post::Gangway)].into_iter().flatten().enumerate().map(|(n, post)| Who::Crew { n: n as u8, post, spot: 0 }).collect();
            yard.seat(&mut b.aboard, &d.model.places, seed(id), key, crew, |w| w.ports.ships.get(id).map_or(Vec::new(), |s| passengers(w, s)));
            yard.carry(&b.aboard, &d.model.places, at);
        } else {
            yard.clear(&mut b.aboard);
        }
        if d.model.lanes.is_empty() {
            continue;
        }
        let w = &yard.sim.world;
        let Some(s) = w.ports.ships.get(id) else { continue };
        let far = at.translation.distance(air.eye) - if b.cars.1.is_empty() { 0.0 } else { 100.0 };
        let want = if far < CARS_REACH { hash_of(&(s.cars, s.cargo.len(), w.ports.car_queue.iter().filter(|q| q.ship == Some(id)).map(|q| q.since).collect::<Vec<_>>())) | 1 } else { 0 };
        if want == b.cars.0 {
            continue;
        }
        b.cars.0 = want;
        for e in b.cars.1.drain(..) {
            yard.commands.entity(e).despawn();
        }
        if want == 0 {
            continue;
        }
        let on = cars(w, id, s);
        for ((model, car), at) in on.iter().zip(parked(&d.model.lanes, on.iter().map(|(m, _)| nd_sim::vehicle::model_length(m)))) {
            let Some(at) = at else { break };
            let mut e = yard.commands.spawn((Transform::from_translation(at), Visibility::default(), super::lot_cars::LotCar(*model), ChildOf(b.hull.root)));
            if let Some(car) = car {
                e.insert(super::close_cars::Number::of_vehicle(*car));
            }
            b.cars.1.push(e.id());
        }
    }
    st.ferries = drawn;
}

pub(super) fn hash_of(x: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// The freighters. [r8] A freighter's hull carries through-cargo aft only; the
/// real boxes it brings and takes stand on its forward bays.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_freighters(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut st: ResMut<ShipRender>,
    mut bm: ResMut<super::boxes::BoxMeshes>,
    mut decks: Local<HashMap<ShipId, (Vec<nd_sim::containers::BoxId>, Vec<Entity>)>>,
    mut q: Query<&mut Transform, With<ShipTag>>,
) {
    let _t = crate::frame_stats::span("sync_freighters");
    let w = &sim.world;
    let ships = || w.ports.ships.iter().filter(|(_, s)| s.kind == ShipKind::Freighter);
    let (despawn, spawn) = reconcile(&mut st.freighters, ships().map(|(id, _)| (id, ())), sim.full_rebuild);
    for e in despawn {
        commands.entity(e).despawn();
    }
    for (id, ()) in spawn {
        let [hull, detail] = st.freighter.get_or_insert_with(|| [boats::freighter_hull(&assets.palette), boats::freighter_detail(&assets.palette)].map(|m| meshes.add(shared_mesh(&m, true)))).clone();
        let e = commands.spawn((Mesh3d(hull), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, ShipTag)).id();
        // [r19-port2] (Harvey F12) Its close-up dressing (bow, bridge windows,
        // funnel, lifeboats, rails), only within the near band.
        commands.spawn((Mesh3d(detail), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, mesh_util::band_range(nd_procgen::DetailBand::Near), ChildOf(e)));
        st.freighters.insert(id, (e, ()));
        decks.remove(&id);
    }
    // [r8] The real boxes aboard each, on its deck, as children of the hull
    // (redrawn when what is aboard changes).
    let day = w.clock.day() as i64;
    decks.retain(|id, _| st.freighters.contains_key(id));
    let slots = if st.freighters.is_empty() { Vec::new() } else { boats::freighter_deck_slots() };
    for (id, (hull, ())) in st.freighters.iter() {
        let aboard = w.ship_deck(*id);
        if decks.get(id).is_some_and(|d| d.0 == aboard) {
            continue;
        }
        if let Some((_, ents)) = decks.remove(id) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
        // [r19-port] (Harvey F16: "all of the containers switch colors
        // without anything happening") Each box keeps its place on the
        // deck while the crane works: the deck is laid out for the whole
        // list it is working (the imports, then the exports), and a box
        // lifted off leaves its slot empty instead of every box behind
        // it moving up one (which repainted the deck at every move).
        let manifest = w.ship_manifest(*id);
        let faces: Vec<nd_sim::containers::BoxFace> = manifest.iter().filter_map(|b| w.containers.boxes.get(*b).map(|r| r.face(*b, day))).collect();
        let mut ents = Vec::new();
        for (k, at, yaw) in super::boxes::lay_out(&faces, &slots) {
            if !aboard.contains(&faces[k].id) {
                continue;
            }
            let parts = bm.get(&mut meshes, &assets.palette, &faces[k]);
            let tf = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-yaw));
            ents.push(super::boxes::spawn_real_box(&mut commands, &mats, &parts, tf, super::boxes::BoxTag { id: faces[k].id, face: faces[k], offset: Vec3::ZERO }, ChildOf(*hull), ShipBoxTag));
        }
        decks.insert(*id, (aboard, ents));
    }
    let f = sim.frac();
    for (id, s) in ships() {
        let (p, dir) = s.drawn(f);
        if let Some(mut tf) = st.freighters.get(&id).and_then(|(e, ())| q.get_mut(*e).ok()) {
            *tf = Transform::from_xyz(p.x, nd_sim::landscape::WATER_LEVEL, p.y).with_rotation(heading(dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full deck: nobody's bumper in the next car, none over the ramp, and
    /// the lanes fill evenly.
    #[test]
    fn cars_stand_nose_to_tail_in_their_lanes() {
        let lanes = nd_procgen::terrain::boats::car_ferry(Livery::Plain).lanes;
        let lengths = |k: usize| [4.4f32, 11.8, 4.9, 3.9][k % 4];
        let at = parked(&lanes, (0..60).map(lengths));
        let set: Vec<(usize, Vec3)> = at.iter().enumerate().filter_map(|(k, a)| Some((k, (*a)?))).collect();
        assert!(set.len() >= 20 && set.len() < 60, "{} cars on the deck", set.len());
        for (i, (k, a)) in set.iter().enumerate() {
            let end = lanes[0][0].x;
            assert!(a.x.abs() + lengths(*k) * 0.5 <= end + 0.01, "car {k} hangs over the end at {a}");
            for (j, b) in &set[i + 1..] {
                assert!((a.z - b.z).abs() > 1.0 || (a.x - b.x).abs() >= (lengths(*k) + lengths(*j)) * 0.5 + 0.5, "cars {k} and {j} touch");
            }
        }
    }

    /// As many are drawn as the sim has aboard, and on an empty boat nobody.
    #[test]
    fn an_empty_boat_carries_nobody() {
        assert!(aboard(Vec::new(), 0).is_empty());
        let known = vec![Who::Citizen(default()), Who::Visitor(default())];
        assert_eq!(aboard(known.clone(), 5).len(), 5);
        assert_eq!(aboard(known.clone(), 5)[..2], known[..]);
        assert_eq!(aboard(known.clone(), 1), known);
    }

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    /// [fix/review-app] A reloaded city reuses ids: the drawn entities must
    /// not survive a `full_rebuild`, and an id drawn as another kind is
    /// redrawn even without one (the ship that kept the old city's model).
    #[test]
    fn reloaded_ids_are_redrawn() {
        let mut drawn: HashMap<u32, (Entity, char)> = HashMap::new();
        let (gone, spawn) = reconcile(&mut drawn, [(1, 'f'), (2, 'y')].into_iter(), false);
        assert!(gone.is_empty());
        assert_eq!(spawn, vec![(1, 'f'), (2, 'y')]);
        drawn.insert(1, (e(10), 'f'));
        drawn.insert(2, (e(11), 'y'));
        // Steady state: nothing to do.
        let (gone, spawn) = reconcile(&mut drawn, [(1, 'f'), (2, 'y')].into_iter(), false);
        assert!(gone.is_empty() && spawn.is_empty());
        // Same id, other kind; 2 gone.
        let (gone, spawn) = reconcile(&mut drawn, [(1, 's')].into_iter(), false);
        assert_eq!(gone.len(), 2);
        assert_eq!(spawn, vec![(1, 's')]);
        assert!(drawn.is_empty());
        // A load with the same ids and kinds still redraws everything.
        drawn.insert(1, (e(12), 's'));
        let (gone, spawn) = reconcile(&mut drawn, [(1, 's')].into_iter(), true);
        assert_eq!(gone, vec![e(12)]);
        assert_eq!(spawn, vec![(1, 's')]);
    }
}
