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
    /// [r19-feat3] Racks drawn slid clear of another (`rack_shifts`), and
    /// the rack refresh they were worked out for.
    shifts: HashMap<u64, SVec2>,
    shifts_for: Option<u64>,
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
/// [r19-flagsR] (PF2/PF6) The ground as drawn (`drawn_ground`), not the
/// sim's 4 m raster (bikes in a park sank into the slope or hovered), and
/// on a street's pavement its top (`KERB_H` over the street's height):
/// at the sim's ground a pavement's bikes stood in it to the hubs, the
/// more where the raster ran down to a lower lot.
/// [r46-boats] Out on a dock's pier, its deck: whoever takes the boat locks
/// their bike up there, and it hung under the pier, on the water.
pub(super) fn rack_ground(w: &nd_sim::World, p: SVec2) -> f32 {
    if let Some(deck) = w.pier_deck_at(p) {
        return deck;
    }
    let kerb = |p: SVec2| nd_procgen::drawn_ground::street_surface(w, p).filter(|(_, pave)| *pave);
    if !w.relief {
        return if kerb(p).is_some() { nd_procgen::depth::KERB_H } else { 0.0 };
    }
    match kerb(p) {
        Some((z, _)) => z + nd_procgen::depth::KERB_H,
        None => nd_procgen::drawn_ground::lie(w, p),
    }
}

/// [r46-boats] How far from its rider the sim leaves a bike without a rack,
/// and how far in from the edge of a pier's deck one stands, meters.
const STEP: f32 = 2.2;
const EDGE: f32 = 0.9;

/// [r46-boats] Where a bike locked to a pole is drawn: where the sim has it,
/// a step to the side of its rider, but not over the edge of the pier they
/// stood on, in the air.
fn pole_spot(w: &nd_sim::World, p: SVec2) -> SVec2 {
    if !w.landscape.is_water(p) {
        return p;
    }
    let docks = w.ports.ports.values().filter(|port| !port.site).map(|port| (port.pier[0], port.pier[1], port.kind.pier().1 * 0.5));
    for (root, tip, half) in docks.chain(w.attractions.piers.values().flat_map(|d| d.spans())) {
        let (len, along, q) = (root.distance(tip), (tip - root).normalize_or_zero(), p - root);
        let side = along.perp();
        let on = along * q.dot(along).min(len - EDGE) + side * q.dot(side).clamp(EDGE - half, half - EDGE);
        // (At a corner, in from two edges.)
        if on.distance(q) < STEP + 1.5 * EDGE && q.dot(along) > -STEP {
            return root + on;
        }
    }
    p
}

/// A bike's slot at a rack whose stand is at `y`: the surface there nearest
/// the stand's level (one deck search per bike spawned, none per frame).
fn rack_slot_ground(w: &nd_sim::World, p: SVec2, y: f32) -> f32 {
    let g = rack_ground(w, p);
    if !w.relief {
        return g;
    }
    // A deck nearer the stand's level than the ground (a quay, a plaza).
    let deck = w.surface_height_near(p, y);
    if (deck - y).abs() + 0.3 < (g - y).abs() { deck } else { g }
}

/// [r19-feat3] (QA3-5) Where each rack is drawn, as an offset from where
/// the sim keeps it: racks whose bikes would stand in another's (two shops'
/// loops at one spot of kerb, a corner's loops on a shop's) are slid along
/// their row, a rack's length at a time, until clear; the lower key keeps
/// its place. Render only: the sim counts the places where they are.
/// [r46-estates] None is slid in front of an estate's gate (`gates`).
pub(super) fn rack_shifts(bp: &nd_sim::bike_parking::BikeParking, gates: &[nd_procgen::street::KeepClear]) -> HashMap<u64, SVec2> {
    let mut out = HashMap::new();
    // Placed racks by 16 m cell, for the neighbours.
    let mut grid: HashMap<(i32, i32), Vec<(SVec2, Vec<SVec2>)>> = HashMap::new();
    let cell = |p: SVec2| ((p.x / 16.0).floor() as i32, (p.y / 16.0).floor() as i32);
    let slots = |r: &BikeRack, shift: SVec2| -> Vec<SVec2> { (0..r.capacity.min(MAX_DRAWN)).map(|i| r.slot(i) + shift).collect() };
    for (k, r) in &bp.racks {
        if matches!(r.kind, RackKind::Park(_)) || r.capacity == 0 {
            continue;
        }
        let clash = |ps: &[SVec2]| {
            let (cx, cy) = cell(r.pos);
            // Side by side in one line a place apart is fine; across each
            // other (a corner's loops on a shop's) a bike's length.
            (cx - 2..=cx + 2).any(|x| (cy - 2..=cy + 2).any(|y| grid.get(&(x, y)).is_some_and(|v| v.iter().any(|(along, qs)| {
                let near = if along.dot(r.along).abs() > 0.9 { 0.7f32 } else { 1.6 };
                ps.iter().any(|p| qs.iter().any(|q| p.distance_squared(*q) < near * near))
            }))))
        };
        let len = r.per_row().min(r.capacity.max(1)) as f32 * SLOT + 0.4;
        let mut shift = SVec2::ZERO;
        let mut ps = slots(r, shift);
        if clash(&ps) {
            // Either way along the row, nearer first.
            for n in 1..=4 {
                let found = [1.0f32, -1.0].into_iter().map(|sg| r.along * (len * n as f32 * sg)).find(|s| {
                    let ps = slots(r, *s);
                    !clash(&ps) && ps.iter().all(|p| nd_procgen::street::clear_of(gates, *p, 0.0))
                });
                if let Some(s) = found {
                    shift = s;
                    break;
                }
            }
            ps = slots(r, shift);
        }
        if shift != SVec2::ZERO {
            out.insert(*k, shift);
        }
        grid.entry(cell(r.pos)).or_default().push((r.along, ps));
    }
    out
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
    // [r19-feat3] Racks slid clear of each other, worked out when the sim
    // refreshes them (hourly), not every tick.
    if st.shifts_for != Some(bp.refreshed) || sim.full_rebuild {
        st.shifts_for = Some(bp.refreshed);
        st.shifts = rack_shifts(bp, &super::streets::gate_strips(w));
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
    let near = band_range(nd_procgen::DetailBand::Near);
    let mid = band_range(nd_procgen::DetailBand::Mid);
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
        // [r19-feat3] Drawn where it is slid to, if another rack's bikes
        // stand where it is.
        let shifted;
        let r = match st.shifts.get(k) {
            Some(d) => {
                shifted = BikeRack { pos: r.pos + *d, ..*r };
                &shifted
            }
            None => r,
        };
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
        let p = pole_spot(w, p);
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

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::bike_parking::BikeParking;

    fn rack(pos: SVec2) -> BikeRack {
        BikeRack { kind: RackKind::Loop, pos, along: SVec2::X, capacity: 6, used: 6, building: None, row: 0 }
    }

    /// [r19-feat3] (QA3-5) Two shops' loops on one spot of kerb: the second
    /// is drawn slid along the kerb, so no bike stands in another; racks
    /// apart stay where the sim has them.
    #[test]
    fn racks_on_one_spot_are_drawn_apart() {
        let mut bp = BikeParking::default();
        bp.racks.insert(1, rack(SVec2::new(10.0, 5.0)));
        bp.racks.insert(2, rack(SVec2::new(11.0, 5.0)));
        bp.racks.insert(3, rack(SVec2::new(40.0, 5.0)));
        let sh = rack_shifts(&bp, &[]);
        assert!(!sh.contains_key(&1) && !sh.contains_key(&3), "{sh:?}");
        let d = sh.get(&2).copied().expect("the second rack slides");
        assert!(d.y.abs() < 1e-4, "along its row");
        let a: Vec<SVec2> = (0..6).map(|i| bp.racks[&1].slot(i)).collect();
        let b: Vec<SVec2> = (0..6).map(|i| bp.racks[&2].slot(i) + d).collect();
        assert!(a.iter().all(|p| b.iter().all(|q| p.distance(*q) >= 0.7)), "bikes still overlap");
        // Across each other (a corner's loops over a shop's): slid too.
        let mut bp2 = BikeParking::default();
        bp2.racks.insert(1, rack(SVec2::new(10.0, 5.0)));
        bp2.racks.insert(2, BikeRack { along: SVec2::Y, ..rack(SVec2::new(10.5, 5.8)) });
        assert!(rack_shifts(&bp2, &[]).contains_key(&2));
        // Bikes in one rack stand a place apart.
        assert!(a.windows(2).all(|w| (w[0].distance(w[1]) - SLOT).abs() < 1e-4));
    }

    /// [r46-estates] Of two racks on one spot beside an estate's gate the
    /// second is not slid in front of the gate but the other way.
    #[test]
    fn no_rack_is_slid_before_a_gate() {
        let mut bp = BikeParking::default();
        bp.racks.insert(1, rack(SVec2::new(10.0, 5.0)));
        bp.racks.insert(2, rack(SVec2::new(10.0, 5.0)));
        let slid = |gates: &[nd_procgen::street::KeepClear]| rack_shifts(&bp, gates)[&2].x;
        let to = slid(&[]);
        let gate = |x: f32| nd_procgen::street::KeepClear { a: SVec2::new(x - 2.0, 4.3), b: SVec2::new(x + 2.0, 4.3), r: 3.0 };
        assert!(slid(&[gate(10.0 + to)]) * to < 0.0, "slid {to} m in front of the gate");
        assert_eq!(slid(&[gate(60.0)]), to, "a gate farther off changes nothing");
    }

    /// [r46-boats] A bike locked up on a ferry's pier stands on its deck, not
    /// on the bed of the river under it.
    #[test]
    fn a_bike_on_a_pier_stands_on_its_deck() {
        use nd_sim::landscape::{LandscapeParams, LandscapePreset, WATER_LEVEL};
        let mut w = nd_sim::World::new(nd_sim::WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..default() });
        w.relief = true;
        w.economy.treasury = 1_000_000.0;
        let r = &w.landscape.rivers[0];
        let p = r.points[r.points.len() / 2];
        let flow = r.flow(r.nearest(p).0);
        let bank = SVec2::new(-flow.y, flow.x) * (r.width * 0.5 + 20.0);
        let dock = (-9..10).find_map(|k| w.place_port(nd_sim::PortKind::FerryTerminal, p + flow * (k as f32 * 60.0) + bank).ok()).expect("a place for a terminal");
        let port = w.ports.ports.values_mut().find(|p| p.building == Some(dock)).expect("its port");
        port.site = false;
        let (deck, [root, tip], half) = (port.deck_height(), port.pier, port.kind.pier().1 * 0.5);
        assert!(deck > WATER_LEVEL + 1.0);
        let (along, len) = ((tip - root).normalize(), root.distance(tip));
        // From the middle of the deck to its edges, and off them as far as a
        // rider steps: over the water, that is; on the bank beside the pier a
        // bike stands on the ground.
        let mut over = 0;
        for a in [0.5 * len, 0.7 * len, 0.9 * len, len - 0.2, len + 1.5] {
            for off in [0.0, 0.3 * half, -0.9 * half, half + 1.5, -half - 1.5] {
                let p = root + along * a + along.perp() * off;
                let q = pole_spot(&w, p);
                if !w.landscape.is_water(p) {
                    assert!(q == p);
                    continue;
                }
                over += 1;
                let y = rack_ground(&w, q);
                assert!((y - deck).abs() < 0.3, "{a} {off}: a bike at {y:.2} m, the pier's deck is at {deck:.2}");
                let r = q - root;
                assert!(r.dot(along) < len - 0.8 && r.perp_dot(along).abs() < half - 0.8, "{a} {off}: a bike over the edge of the deck");
                assert!(a > len - 1.0 || off.abs() > 0.5 * half || q.distance(p) < 1e-3, "one well on the deck stays where it is");
            }
        }
        assert!(over >= 20, "only {over} places over the water");
    }
}
