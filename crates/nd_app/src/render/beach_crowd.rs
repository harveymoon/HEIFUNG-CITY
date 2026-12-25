//! [r31-island] (PT31-6) The hour's beach crowd drawn with today's figure.
//!
//! A beach's crowd is the sim's own people on the sand (drawn by
//! `sync_citizens` as themselves, sitting on their towels) and the rest of
//! the hour's reckoning (`BeachState::visitors`: residents and visitors who
//! are not walked by the sim). That rest used to be baked into the beach's
//! mesh as three boxes per bather; a real citizen sitting on the same towel
//! sat inside one ("weird blocky human looking forms on the beaches",
//! Harvey's flag PT31-6). Now the procgen beach has towels, umbrellas and
//! loungers only, and this draws the rest of the crowd with the people's
//! own figure model (`nd_procgen::people`): in swimwear, lying on their
//! backs or sitting up, on the towel spots nobody real holds. By day only:
//! after dusk the sand empties (`nd_sim::shore::beach_dark`).

use super::*;
use nd_procgen::people::{person_key, PersonKey, OUTFIT_SWIM, SIT_GROUND};

/// A stand-in bather (not a citizen: nothing to select or follow).
#[derive(Component)]
pub(super) struct BeachBather;

/// Drawn within this of the camera (a figure is a few pixels past it).
const REACH: f32 = 650.0;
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
    pub key: PersonKey,
    pub stature: f32,
}

/// The stand-ins for one lot of sand: `n` of them on the towel `spots`
/// (centre, yaw) in hash order, none on a spot within [`TAKEN`] of a real
/// sitter's seat, nor where the towel is `packed` away (quarters of them).
/// Pure, for the test.
pub(super) fn bathers_on(spots: &[(SVec2, f32)], taken: &[SVec2], packed: u8, n: usize, seed: u64, sea: SVec2) -> Vec<Bather> {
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
        let lying = (h >> 16) % 5 < 3;
        let key = PersonKey { outfit: OUTFIT_SWIM, sit: if lying { 0 } else { SIT_GROUND }, ..person_key(&look, age, class, false) };
        // The towel runs along `along`; the old figure's head lay at its
        // back end (`p - along`). Sitting up, they look out to sea.
        let along = SVec2::new(yaw.cos(), yaw.sin());
        let dir = if lying { -along } else if sea != SVec2::ZERO { sea } else { along };
        out.push(Bather { at: p, dir, lying, key, stature: look.stature(age) });
    }
    out
}

/// The figure's pose: lying on their back along `dir` (feet at the towel's
/// foot, face up) or sitting up facing `dir`.
pub(super) fn bather_transform(b: &Bather, ground: f32) -> Transform {
    let mut t = Transform::from_translation(Vec3::new(b.at.x, ground, b.at.y));
    t.scale = Vec3::splat(b.stature);
    if b.lying {
        let head = Vec3::new(b.dir.x, 0.0, b.dir.y).normalize_or(Vec3::X);
        // Local +Y (feet to head) along the towel, local +X (the way the
        // figure faces) up: on their back.
        let x = Vec3::Y;
        let y = head;
        let z = x.cross(y);
        t.rotation = Quat::from_mat3(&Mat3::from_cols(x, y, z));
        // The feet at the towel's foot, the body a hand above the sand.
        let half = 0.85 * b.stature;
        t.translation += -head * half + Vec3::Y * 0.12;
    } else {
        // The figures face local +X (`citizens.rs`: rotation_y(-heading)).
        t.rotation = Quat::from_rotation_y(-b.dir.y.atan2(b.dir.x));
        t.translation.y += 0.02;
    }
    t
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_beach_crowd(
    mut commands: Commands,
    sim: Res<Sim>,
    mut people: ResMut<people::PeopleRender>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time>,
    mut state: Local<(Option<u64>, f32, u64)>,
    mut pool: Local<Vec<Entity>>,
    mut q: Query<(&mut Transform, &mut Visibility, &mut Mesh3d), With<BeachBather>>,
) {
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
    let mut todo: Vec<(Bather, f32)> = Vec::new();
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
            let Some(look) = nd_procgen::buildings::shore::shore_look(w, bid).and_then(|l| l.beach) else { continue };
            if look.closed || look.bathers == 0 {
                continue;
            }
            let Some(park) = lot.park.as_ref() else { continue };
            let ground = w.lot_pad(b.lot);
            for bather in bathers_on(&park.benches, seats.get(&bid).unwrap_or(&none), look.packed, look.bathers as usize, b.seed, lot.shore.seaward) {
                todo.push((bather, ground));
            }
        }
    }
    let mat = people.material(&mut materials, &mut images);
    while pool.len() < todo.len() {
        let e = commands.spawn((Mesh3d(Handle::default()), MeshMaterial3d(mat.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, BeachBather, VisibilityRange::abrupt(0.0, REACH))).id();
        pool.push(e);
    }
    for (k, e) in pool.iter().enumerate() {
        match todo.get(k) {
            Some((b, ground)) => {
                let Some(mesh) = people.mesh_for(b.key, &mut meshes) else { continue };
                let t = bather_transform(b, *ground);
                match q.get_mut(*e) {
                    Ok((mut tf, mut v, mut m)) => {
                        *tf = t;
                        if m.0 != mesh {
                            m.0 = mesh;
                        }
                        v.set_if_neq(Visibility::Inherited);
                    }
                    // Spawned this frame: set it through the commands.
                    Err(_) => {
                        commands.entity(*e).insert((t, Mesh3d(mesh), Visibility::Inherited));
                    }
                }
            }
            None => {
                if let Ok((_, mut v, _)) = q.get_mut(*e) {
                    v.set_if_neq(Visibility::Hidden);
                }
            }
        }
    }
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
        let a = bathers_on(&spots, &taken, 0, 25, 9, SVec2::Y);
        assert_eq!(a.len(), 25);
        assert_eq!(a, bathers_on(&spots, &taken, 0, 25, 9, SVec2::Y));
        for b in &a {
            assert!(taken.iter().all(|t| t.distance(b.at) >= TAKEN), "a stand-in on a real sitter's towel at {}", b.at);
            assert_eq!(b.key.outfit, OUTFIT_SWIM);
        }
        // Never more than the free towels.
        assert_eq!(bathers_on(&spots, &taken, 0, 500, 9, SVec2::Y).len(), spots.len() - 2);
        // [r45-crowd] In a drizzle only where a towel is still out.
        assert_eq!(bathers_on(&spots, &[], 3, 500, 9, SVec2::Y).len(), spots.len() / 4);
        assert!(a.iter().any(|b| b.lying) && a.iter().any(|b| !b.lying));
    }

    /// Lying: on their back (the face up), the body along the towel, a hand
    /// above the sand.
    #[test]
    fn a_lying_bather_is_on_their_back_along_the_towel() {
        let spots = towels();
        let b = bathers_on(&spots, &[], 0, 40, 3, SVec2::Y).into_iter().find(|b| b.lying).expect("someone lying");
        let t = bather_transform(&b, 2.0);
        let face = t.rotation * Vec3::X;
        let body = t.rotation * Vec3::Y;
        assert!(face.y > 0.99, "face {face}");
        assert!(body.y.abs() < 1e-4 && (SVec2::new(body.x, body.z) - b.dir).length() < 1e-3, "body {body}");
        // The middle of the body over the towel's centre.
        let mid = t.translation + body * 0.85 * b.stature;
        assert!((SVec2::new(mid.x, mid.z) - b.at).length() < 0.05 && (mid.y - 2.12).abs() < 1e-3);
    }
}
