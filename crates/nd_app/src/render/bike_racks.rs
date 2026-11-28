//! [bike-parking] Bike racks, pavement loops and the bikes locked at them
//! (`nd_sim::bike_parking`): a stand mesh per rack (shared by racks of one
//! kind and size), and the shared coarse bicycle in each place the sim
//! fills, plus bikes locked to poles. Both within the near detail bands, so
//! a city of thousands of parked bikes costs only what is close.

use super::*;
use nd_sim::bike_parking::{BikeRack, RackKind, SLOT};

/// Bikes drawn at one rack at most (a big bike park shows its first rows).
const MAX_DRAWN: u16 = 240;
/// Bike frame colours (a coarse mesh each).
const FRAMES: [[f32; 3]; 8] = [[0.62, 0.08, 0.07], [0.08, 0.2, 0.55], [0.1, 0.1, 0.11], [0.85, 0.85, 0.82], [0.1, 0.42, 0.22], [0.9, 0.6, 0.05], [0.45, 0.47, 0.5], [0.05, 0.55, 0.62]];

#[derive(Resource, Default)]
pub(super) struct BikeRackRender {
    /// Tick and rack refresh last drawn for.
    key: Option<(u64, u64)>,
    racks: HashMap<u64, Drawn>,
    poles: HashMap<nd_sim::CitizenId, ((i32, i32), Entity)>,
    stands: HashMap<(u8, u16, u16), Handle<Mesh>>,
    bikes: Vec<Handle<Mesh>>,
    /// [AR2] Pole bikes seen this tick (kept to save an allocation a tick).
    seen: std::collections::HashSet<nd_sim::CitizenId>,
}

struct Drawn {
    /// Where and how big the rack was when its stand was drawn.
    sig: (i32, i32, u16, u16, u8),
    /// [QA3-6] The height the stand was set at (only changes with `sig`),
    /// so a frame adopting a new tick does no deck search per rack.
    y: f32,
    stand: Option<Entity>,
    bikes: Vec<Entity>,
}

#[derive(Component)]
pub(super) struct BikeRackTag;

fn kind_tag(k: RackKind) -> u8 {
    match k {
        RackKind::Building => 0,
        RackKind::Loop => 1,
        RackKind::Corner => 2,
        RackKind::BusStop => 3,
        RackKind::Rail => 4,
        RackKind::Metro => 5,
        RackKind::Cable => 6,
        RackKind::Park(_) => 7,
    }
}

/// The stands of a rack in its own frame (x along the rack, z the way the
/// bikes point): a Sheffield hoop between every two places, galvanised.
fn stand_mesh(r: &BikeRack) -> MeshData {
    let mut m = MeshData::default();
    let steel = [0.55, 0.57, 0.6, 1.0];
    let local = BikeRack { pos: SVec2::ZERO, along: SVec2::X, ..*r };
    let n = r.capacity.min(MAX_DRAWN);
    let mut i = 0;
    while i < n {
        let a = local.slot(i);
        let b = local.slot((i + 1).min(n - 1));
        let c = (a + b) * 0.5;
        let (x, z) = (c.x, c.y);
        let (h, half) = (0.8, 0.34);
        m.tube(Vec3::new(x, 0.0, z - half), Vec3::new(x, h - 0.08, z - half), 0.025, 5, steel);
        m.tube(Vec3::new(x, 0.0, z + half), Vec3::new(x, h - 0.08, z + half), 0.025, 5, steel);
        m.tube(Vec3::new(x, h - 0.08, z - half), Vec3::new(x, h, z - half + 0.08), 0.025, 5, steel);
        m.tube(Vec3::new(x, h - 0.08, z + half), Vec3::new(x, h, z + half - 0.08), 0.025, 5, steel);
        m.tube(Vec3::new(x, h, z - half + 0.08), Vec3::new(x, h, z + half - 0.08), 0.025, 5, steel);
        i += 2;
    }
    m
}

fn bike_mesh(frame: [f32; 3]) -> Mesh {
    let mut g = Geometry::default();
    nd_procgen::props::bicycle_local(&mut g, nd_procgen::props::Bike::plain(frame));
    let mut all = MeshData::default();
    for (_, m) in g.iter() {
        all.append(m);
    }
    mesh_with_usage(&all, false, RenderAssetUsages::default())
}

/// [QA3-3] The level a rack (or a bike locked to a pole) stands on: the
/// surface nearest the built ground, so a raised road over it does not lift
/// it onto the deck (a deck at ground level, a quay or a plaza, still counts).
pub(super) fn rack_ground(w: &nd_sim::World, p: SVec2) -> f32 {
    if !w.relief {
        return 0.0;
    }
    w.surface_height_near(p, w.ground_height(p))
}

/// A bike's slot at a rack whose stand is at `y`: the surface there nearest
/// the stand's level (one deck search per bike spawned, none per frame).
fn rack_slot_ground(w: &nd_sim::World, p: SVec2, y: f32) -> f32 {
    if !w.relief {
        return 0.0;
    }
    w.surface_height_near(p, y)
}

/// Turn local +z (a bike's length) to the world direction `d`.
fn yaw_to(d: SVec2) -> Quat {
    Quat::from_rotation_y(d.x.atan2(d.y))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_bike_racks(mut commands: Commands, sim: Res<Sim>, mats: Res<Materials>, mut st: ResMut<BikeRackRender>, mut meshes: ResMut<Assets<Mesh>>) {
    let _t = crate::frame_stats::span("sync_bike_racks");
    let w = &sim.world;
    let bp = &w.vehicles.bikes;
    let key = (w.clock.tick, bp.refreshed);
    if st.key == Some(key) && !sim.full_rebuild {
        return;
    }
    st.key = Some(key);
    if sim.full_rebuild {
        for (_, d) in st.racks.drain() {
            if let Some(e) = d.stand {
                commands.entity(e).despawn();
            }
            for e in d.bikes {
                commands.entity(e).despawn();
            }
        }
        for (_, (_, e)) in st.poles.drain() {
            commands.entity(e).despawn();
        }
    }
    if st.bikes.is_empty() {
        st.bikes = FRAMES.iter().map(|f| meshes.add(bike_mesh(*f))).collect();
    }
    let mat = mats.surface(Surface::Matte);
    // [QA3-3] The level a rack stands on: the ground (or a deck at the
    // ground's height), never a raised road over it. `surface_height` gave
    // the deck over the point, so a drive-thru's loops under a viaduct
    // stood in its traffic lane 12 m up.
    let ground = |p: SVec2| rack_ground(w, p);
    let near = band_range(nd_procgen::DetailBand::Near, false);
    let mid = band_range(nd_procgen::DetailBand::Mid, false);
    // Racks gone.
    let gone: Vec<u64> = st.racks.keys().copied().filter(|k| !bp.racks.contains_key(k)).collect();
    for k in gone {
        if let Some(d) = st.racks.remove(&k) {
            if let Some(e) = d.stand {
                commands.entity(e).despawn();
            }
            for e in d.bikes {
                commands.entity(e).despawn();
            }
        }
    }
    for (k, r) in &bp.racks {
        let sig = ((r.pos.x * 10.0) as i32, (r.pos.y * 10.0) as i32, r.capacity, r.row, kind_tag(r.kind));
        let fresh = st.racks.get(k).is_none_or(|d| d.sig != sig);
        if fresh {
            // [AR2] Height and turn only for a rack (re)drawn, not every tick.
            let y = ground(r.pos);
            let turn = Quat::from_rotation_y((-r.along.y).atan2(r.along.x));
            if let Some(d) = st.racks.remove(k) {
                if let Some(e) = d.stand {
                    commands.entity(e).despawn();
                }
                for e in d.bikes {
                    commands.entity(e).despawn();
                }
            }
            // A bike park's rails are its building's mesh.
            let stand = (!matches!(r.kind, RackKind::Park(_))).then(|| {
                let mesh = st.stands.entry((sig.4, r.capacity, r.row)).or_insert_with(|| meshes.add(mesh_with_usage(&stand_mesh(r), false, RenderAssetUsages::default()))).clone();
                commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::from_translation(Vec3::new(r.pos.x, y, r.pos.y)).with_rotation(turn), NotShadowCaster, mid.clone(), BikeRackTag)).id()
            });
            st.racks.insert(*k, Drawn { sig, y, stand, bikes: Vec::new() });
        }
        let want = r.used.min(r.capacity).min(MAX_DRAWN) as usize;
        let have = st.racks[k].bikes.len();
        if want < have {
            let d = st.racks.get_mut(k).unwrap();
            for e in d.bikes.drain(want..) {
                commands.entity(e).despawn();
            }
        } else if want > have {
            let y = st.racks[k].y;
            let out = SVec2::new(-r.along.y, r.along.x);
            let mut add = Vec::new();
            for i in have..want {
                let p = r.slot(i as u16);
                let colour = (nd_sim::hash::mix(*k, i as u64) % FRAMES.len() as u64) as usize;
                // A hand's width either way, so a row is not a parade.
                let skew = (nd_sim::hash::mix01(*k, i as u64 + 99) - 0.5) * 0.25;
                let rot = yaw_to(out) * Quat::from_rotation_y(skew);
                let e = commands.spawn((Mesh3d(st.bikes[colour].clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(Vec3::new(p.x, rack_slot_ground(w, p, y), p.y)).with_rotation(rot), NotShadowCaster, near.clone(), BikeRackTag)).id();
                add.push(e);
            }
            st.racks.get_mut(k).unwrap().bikes.extend(add);
        }
    }
    // Bikes locked to poles, leaning a little.
    // [AR2] The set is kept between ticks (cleared, not rebuilt).
    let mut seen = std::mem::take(&mut st.seen);
    seen.clear();
    for (id, p) in bp.poles() {
        seen.insert(id);
        let at = ((p.x * 10.0) as i32, (p.y * 10.0) as i32);
        if st.poles.get(&id).is_some_and(|(a, _)| *a == at) {
            continue;
        }
        if let Some((_, e)) = st.poles.remove(&id) {
            commands.entity(e).despawn();
        }
        let h = slotmap::Key::data(&id).as_ffi();
        let yaw = nd_sim::hash::mix01(h, 11) * std::f32::consts::TAU;
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(0.12);
        let colour = (h % FRAMES.len() as u64) as usize;
        let e = commands.spawn((Mesh3d(st.bikes[colour].clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(Vec3::new(p.x, ground(p), p.y)).with_rotation(rot), NotShadowCaster, near.clone(), BikeRackTag)).id();
        st.poles.insert(id, (at, e));
    }
    if st.poles.len() > seen.len() {
        let stale: Vec<nd_sim::CitizenId> = st.poles.keys().copied().filter(|id| !seen.contains(id)).collect();
        for id in stale {
            if let Some((_, e)) = st.poles.remove(&id) {
                commands.entity(e).despawn();
            }
        }
    }
    st.seen = seen;
    let _ = SLOT;
}
