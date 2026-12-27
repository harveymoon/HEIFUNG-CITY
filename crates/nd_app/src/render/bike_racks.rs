//! [bike-parking] Bike racks, pavement loops and the bikes locked at them
//! (`nd_sim::bike_parking`): a stand mesh per rack (shared by racks of one
//! kind and size), and the shared coarse bicycle in each place the sim
//! fills, plus bikes locked to poles. Both within the near detail bands, so
//! a city of thousands of parked bikes costs only what is close.
//!
//! [r45-polish] A bike that found no rack stands beside others like it, along
//! the curb or on open ground ([`Ground`]); those a building has about it stand
//! here too ([`left`]); and one within [`CLOSE`] of the eye is the bike its
//! rider rides (`close_bikes`).

use super::*;
use crate::camera::OrbitCamera;
use nd_procgen::street::{clear_of, KeepClear};
use nd_sim::bike_parking::{BikeRack, RackKind, SLOT};
use nd_sim::geom::{point_in_polygon, project_on_segment, Grid};
use nd_sim::zoning::SIDEWALK;

/// Bikes drawn at one rack at most (a big bike park shows its first rows).
const MAX_DRAWN: u16 = 240;
/// Bike frame colors (a coarse mesh each).
const FRAMES: [[f32; 3]; 8] = [[0.62, 0.08, 0.07], [0.08, 0.2, 0.55], [0.1, 0.1, 0.11], [0.85, 0.85, 0.82], [0.1, 0.42, 0.22], [0.9, 0.6, 0.05], [0.45, 0.47, 0.5], [0.05, 0.55, 0.62]];

#[derive(Resource, Default)]
pub(super) struct BikeRackRender {
    /// Tick and rack refresh last drawn for.
    key: Option<(u64, u64)>,
    racks: HashMap<u64, Drawn>,
    stands: HashMap<(u8, u16, u16), Handle<Mesh>>,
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

/// [r45-polish] The bikes without a rack near the eye ([`sync_pole_bikes`]).
#[derive(Default)]
pub(super) struct PoleBikes {
    /// The tick and the rack refresh they were last looked at for, and from
    /// where (None: there are more to stand).
    key: Option<((u64, u64), Vec3)>,
    look: u64,
    bikes: HashMap<nd_sim::CitizenId, Left>,
    ground: Ground,
}

/// A bike without a rack: where the sim has it, where it is drawn, which way it
/// stands there (None: no room anywhere near), and when it was last looked at.
struct Left {
    at: (i32, i32),
    spot: Option<([SVec2; 2], Entity)>,
    look: u64,
}

/// [r45-polish] A parked bike, of one of the [`FRAMES`], to be given its mesh
/// ([`dress_bikes`]).
#[derive(Component)]
pub(super) struct Parked(u8);

/// The bike `b` that a building has about it: its frame the one of [`FRAMES`]
/// most like its own.
pub(super) fn left(b: &nd_procgen::LeftBike) -> impl Bundle {
    let off = |f: &[f32; 3]| (0..3).map(|i| (f[i] - b.frame[i]).powi(2)).sum::<f32>();
    let frame = (0..FRAMES.len()).min_by(|i, j| off(&FRAMES[*i]).total_cmp(&off(&FRAMES[*j]))).unwrap_or(0);
    (Transform::from_translation(b.at).with_rotation(yaw_to(SVec2::from_angle(b.yaw))), Visibility::default(), Parked(frame as u8))
}

/// Where the coarse bike takes over from the one its rider rides, m; the close
/// one is hung on bikes within the first of the next two and taken off past the
/// second, looked at again when the eye has moved the third.
const CLOSE: std::ops::Range<f32> = 18.0..22.0;
const HANG: f32 = 28.0;
const KEEP: f32 = 34.0;
const MOVED: f32 = 3.0;
/// A bike without a rack gets its place when the eye comes this near (m), a
/// little past where it is drawn from, and is forgotten past the second; the
/// most of them that get one in a frame, the nearest first.
const STAND: f32 = nd_procgen::DetailBand::Near.range() + 40.0;
const FORGET: f32 = STAND + 40.0;
const STAND_UP: usize = 8;

fn coarse_range() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange { start_margin: CLOSE, ..band_range(nd_procgen::DetailBand::Near) }
}

/// A bike's length and its handlebar's width, with a hand's width of air, m.
const BIKE: [f32; 2] = [1.85, 0.62];
/// How far off the curb a row of them stands.
const OFF_CURB: f32 = 0.42;

/// [r45-polish] What there is around the places where bikes are left without a
/// rack. The sim has each a step from where its rider went in or sat down: a
/// dozen of them lay in one heap at a beach's stairs, others stood in people on
/// their towels and hung in the air on the wall behind them.
#[derive(Default)]
struct Ground {
    key: Option<(u64, u64, usize)>,
    /// The built lots.
    lots: Vec<nd_sim::LotId>,
    grid: Grid,
    /// Seats of benches and on towels by [`CELL`], with the lot they are on.
    seats: HashMap<(i32, i32), Vec<(SVec2, nd_sim::LotId)>>,
    /// Racks and gates.
    keep: Vec<KeepClear>,
}

const CELL: f32 = 8.0;

fn cell_of(p: SVec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// Do two bikes stand in each other? (Each: its middle and its heading.)
fn clash([p, a]: [SVec2; 2], [q, b]: [SVec2; 2]) -> bool {
    let d = p - q;
    [a, b].iter().all(|u| d.dot(*u).abs() < BIKE[0] - 0.05 && d.dot(u.perp()).abs() < BIKE[1] - 0.05)
}

impl Ground {
    fn refresh(&mut self, w: &nd_sim::World, generation: u64) {
        let bp = &w.vehicles.bikes;
        let key = (generation, bp.refreshed, w.lots.len());
        if self.key == Some(key) {
            return;
        }
        let built = |l: &nd_sim::Lot| l.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.land_use != nd_sim::LandUse::Park);
        self.key = Some(key);
        self.lots = w.lots.iter().filter(|(_, l)| l.polygon.len() > 2 && built(l)).map(|(id, _)| id).collect();
        self.grid = Grid::new(24.0, self.lots.iter().map(|id| nd_sim::geom::bounds(&w.lots[*id].polygon)));
        self.seats.clear();
        for &(node, lot, facing) in &w.walk.benches {
            for s in nd_sim::world::benches::seat_positions(w.walk.nodes[node as usize].pos, facing) {
                self.seats.entry(cell_of(s)).or_default().push((s, lot));
            }
        }
        let gates = super::streets::gate_strips(w);
        self.keep = super::streets::rack_strips(bp, &gates);
        self.keep.extend(gates);
    }

    /// Where a bike left at `p` stands, its middle and its heading, among those
    /// that stand there already: in a row along the curb of the street it is
    /// on, on open ground side by side around where it was left; on level
    /// ground, clear of the road, of crossings, racks, gates and buildings, of
    /// park paths and of whoever sits near.
    fn stand(&self, w: &nd_sim::World, p: SVec2, others: &[[SVec2; 2]]) -> Option<[SVec2; 2]> {
        let on_ground = |s: &nd_sim::roads::Segment| s.is_street() && !s.bridge && !s.viaduct && !s.tunnel;
        let curb = w.roads.nearest_where_within(p, 24.0, on_ground).and_then(|(sid, _, q)| {
            let (a, b) = w.roads.segment_points(sid);
            let along = (b - a).normalize_or(SVec2::X);
            let half = w.roads.segment(sid).half_width();
            let out = if (p - q).dot(along.perp()) < 0.0 { -along.perp() } else { along.perp() };
            ((p - q).dot(out) < half + SIDEWALK + 2.0).then(|| (a + along * (p - a).dot(along) + out * (half + OFF_CURB), along, out))
        });
        // The seats near, and the paths of the park they are in.
        let (cx, cy) = cell_of(p);
        let seats: Vec<(SVec2, nd_sim::LotId)> = (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))).filter_map(|k| self.seats.get(&k)).flatten().copied().collect();
        let mut parks: Vec<nd_sim::LotId> = seats.iter().map(|s| s.1).collect();
        parks.sort_unstable();
        parks.dedup();
        let plans: Vec<&nd_sim::park::ParkLayout> = parks.iter().filter_map(|l| w.lots.get(*l)?.park.as_ref()).collect();
        let paths = || plans.iter().flat_map(|l| l.paths.iter().flat_map(|path| path.windows(2).map(|s| (s[0], s[1], nd_sim::park::path_width(l.tier) * 0.5))));
        let (from, along, spots) = match curb {
            Some((at, along, out)) => (at, along, (-9..=9).flat_map(|i| (0..2).map(move |j| (i as f32 * BIKE[0], j as f32 * BIKE[1]))).map(|(a, c)| (a.abs() + c * 8.0, along * a + out * c)).collect::<Vec<_>>()),
            None => {
                // As the nearest path runs, else as the first one here chose.
                let near = paths().min_by(|a, b| project_on_segment(p, a.0, a.1).1.distance_squared(p).total_cmp(&project_on_segment(p, b.0, b.1).1.distance_squared(p)));
                let along = near.map_or_else(|| SVec2::from_angle(nd_sim::hash::mix01(cx as u64, cy as u64) * std::f32::consts::PI), |s| (s.1 - s.0).normalize_or(SVec2::X));
                (p, along, (-4..=4).flat_map(|i| (-8..=8).map(move |j| (i as f32 * BIKE[0], j as f32 * BIKE[1]))).map(|(a, c)| (a.hypot(c), along * a + along.perp() * c)).collect())
            }
        };
        let keep: Vec<KeepClear> = self.keep.iter().filter(|k| k.gap(from) < 20.0).copied().collect();
        let others: Vec<[SVec2; 2]> = others.iter().filter(|o| o[0].distance_squared(from) < 24.0 * 24.0).copied().collect();
        let crossings: Vec<SVec2> = w.walk.crossings.iter().filter(|c| !c.closed && c.mid.distance_squared(from) < 45.0 * 45.0).flat_map(|c| [c.a, c.b]).map(|n| w.walk.nodes[n as usize].pos).collect();
        let free = |q: SVec2| {
            let ends = [q - along * 0.8, q, q + along * 0.8];
            ends.iter().all(|e| !w.roads.on_asphalt(*e) && clear_of(&keep, *e, 0.35))
                && !others.iter().any(|o| clash([q, along], *o))
                && crossings.iter().all(|c| c.distance_squared(q) > 9.0)
                && seats.iter().all(|(s, _)| (s - q).dot(along).abs() > 1.8 || (s - q).dot(along.perp()).abs() > 1.1)
                && paths().all(|(a, b, half)| ends.iter().all(|e| project_on_segment(*e, a, b).1.distance(*e) > half + 0.4))
                && !self.grid.in_box(q, q).into_iter().any(|k| w.lots.get(self.lots[k as usize]).is_some_and(|l| ends.iter().any(|e| point_in_polygon(*e, &l.polygon))))
        };
        stand_near(from, along, spots, |q| rack_ground(w, q), free).map(|q| [q, along])
    }
}

/// The first of the `spots` around `from` (each with how much it is worth to
/// go there) that is free and level.
fn stand_near(from: SVec2, along: SVec2, mut spots: Vec<(f32, SVec2)>, height: impl Fn(SVec2) -> f32, free: impl Fn(SVec2) -> bool) -> Option<SVec2> {
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let under = [along * 0.55, along * -0.55, along.perp() * 0.45, along.perp() * -0.45];
    spots.into_iter().map(|(_, by)| from + by).find(|q| {
        let y = height(*q);
        free(*q) && under.iter().all(|d| (height(*q + *d) - y).abs() < 0.12)
    })
}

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
/// bikes point): a Sheffield hoop between every two places, galvanized.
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
    }
    // [r19-feat3] Racks slid clear of each other, worked out when the sim
    // refreshes them (hourly), not every tick.
    if st.shifts_for != Some(bp.refreshed) || sim.full_rebuild {
        st.shifts_for = Some(bp.refreshed);
        st.shifts = rack_shifts(bp, &super::streets::gate_strips(w));
    }
    let mat = mats.surface(Surface::Matte);
    // [QA3-3] The level a rack stands on: the ground (or a deck at the
    // ground's height), never a raised road over it. `surface_height` gave
    // the deck over the point, so a drive-thru's loops under a viaduct
    // stood in its traffic lane 12 m up.
    let ground = |p: SVec2| rack_ground(w, p);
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
                commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::from_translation(Vec3::new(r.pos.x, y, r.pos.y)).with_rotation(turn), NotShadowCaster, mid.clone())).id()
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
                let color = (nd_sim::hash::mix(*k, i as u64) % FRAMES.len() as u64) as usize;
                // A hand's width either way, so a row is not a parade.
                let skew = (nd_sim::hash::mix01(*k, i as u64 + 99) - 0.5) * 0.25;
                let rot = yaw_to(out) * Quat::from_rotation_y(skew);
                let e = commands.spawn((Transform::from_translation(Vec3::new(p.x, rack_slot_ground(w, p, y), p.y)).with_rotation(rot), Visibility::default(), Parked(color as u8))).id();
                add.push(e);
            }
            st.racks.get_mut(k).unwrap().bikes.extend(add);
        }
    }
}

/// [r45-polish] The bikes locked to poles near the eye, leaning a little. (All
/// of a city's thousands were looked at at every tick, and found a place at
/// once when it was loaded.)
pub(super) fn sync_pole_bikes(mut commands: Commands, sim: Res<Sim>, mut st: Local<PoleBikes>, cams: Query<&GlobalTransform, With<OrbitCamera>>) {
    let _t = crate::frame_stats::span("sync_pole_bikes");
    let Ok(eye) = cams.single().map(|t| t.translation()) else { return };
    let (w, st) = (&sim.world, &mut *st);
    let bp = &w.vehicles.bikes;
    let key = (w.clock.tick, bp.refreshed);
    if !sim.full_rebuild && st.key.is_some_and(|(k, from)| k == key && from.distance(eye) < MOVED) {
        return;
    }
    let from = SVec2::new(eye.x, eye.z);
    let up = eye.y - rack_ground(w, from);
    let place = |p: SVec2| ((p.x * 10.0) as i32, (p.y * 10.0) as i32);
    st.look += 1;
    let look = st.look;
    let mut new: Vec<(f32, nd_sim::CitizenId, SVec2)> = Vec::new();
    for (id, p) in bp.poles() {
        let d = p.distance_squared(from) + up * up;
        if d > FORGET * FORGET {
            continue;
        }
        match st.bikes.get_mut(&id) {
            Some(l) if l.at == place(p) && !sim.full_rebuild => l.look = look,
            _ if d < STAND * STAND => new.push((d, id, p)),
            _ => {}
        }
    }
    st.bikes.retain(|_, l| {
        let keep = l.look == look;
        if let Some((_, e)) = l.spot.filter(|_| !keep) {
            commands.entity(e).despawn();
        }
        keep
    });
    new.sort_by(|a, b| a.0.total_cmp(&b.0));
    st.key = (new.len() <= STAND_UP).then_some((key, eye));
    if !new.is_empty() {
        st.ground.refresh(w, sim.generation);
    }
    for (_, id, left) in new.into_iter().take(STAND_UP) {
        let p = pole_spot(w, left);
        let h = slotmap::Key::data(&id).as_ffi();
        let others: Vec<[SVec2; 2]> = st.bikes.values().filter_map(|l| l.spot).map(|s| s.0).filter(|s| s[0].distance_squared(p) < 60.0 * 60.0).collect();
        let spot = st.ground.stand(w, p, &others).map(|[q, along]| {
            let ahead = if h & 1 == 0 { along } else { -along };
            let rot = yaw_to(ahead) * Quat::from_rotation_y((nd_sim::hash::mix01(h, 11) - 0.5) * 0.12) * Quat::from_rotation_z(0.12);
            let color = (h / 2 % FRAMES.len() as u64) as usize;
            ([q, along], commands.spawn((Transform::from_translation(Vec3::new(q.x, rack_ground(w, q), q.y)).with_rotation(rot), Visibility::default(), Parked(color as u8))).id())
        });
        st.bikes.insert(id, Left { at: place(left), spot, look });
    }
}

/// Give the bikes that are new their coarse mesh.
pub(super) fn dress_bikes(mut commands: Commands, mats: Res<Materials>, mut meshes: ResMut<Assets<Mesh>>, mut looks: Local<Vec<Handle<Mesh>>>, fresh: Query<(Entity, &Parked), Without<Mesh3d>>) {
    if fresh.is_empty() {
        return;
    }
    if looks.is_empty() {
        *looks = FRAMES.iter().map(|f| meshes.add(bike_mesh(*f))).collect();
    }
    for (e, bike) in &fresh {
        commands.entity(e).try_insert((Mesh3d(looks[bike.0 as usize].clone()), MeshMaterial3d(mats.surface(Surface::Matte)), NotShadowCaster, coarse_range()));
    }
}

/// [r45-polish] Near the eye a parked bike is the one its rider rides, hung on
/// the coarse one, and casts a shadow.
pub(super) fn close_bikes(
    mut commands: Commands,
    mats: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut looks: Local<Vec<Handle<Mesh>>>,
    mut last: Local<Option<Vec3>>,
    cams: Query<&GlobalTransform, With<OrbitCamera>>,
    fresh: Query<(), Added<Parked>>,
    bikes: Query<(Entity, &Transform, &Parked, Has<Children>)>,
) {
    let _t = crate::frame_stats::span("close_bikes");
    let Ok(eye) = cams.single().map(|t| t.translation()) else { return };
    if fresh.is_empty() && last.is_some_and(|l| l.distance(eye) < MOVED) {
        return;
    }
    *last = Some(eye);
    for (e, at, bike, hung) in &bikes {
        let d = at.translation.distance_squared(eye);
        if !hung && d < HANG * HANG {
            if looks.is_empty() {
                looks.extend(FRAMES.iter().enumerate().map(|(i, f)| meshes.add(mesh_with_usage(&nd_procgen::props::bicycle_close(*f, i % 3 == 0), false, RenderAssetUsages::default()))));
            }
            let range = bevy::camera::visibility::VisibilityRange { start_margin: 0.0..0.0, end_margin: CLOSE, use_aabb: false };
            super::fresh_children::spawn_on(&mut commands, e, (Mesh3d(looks[bike.0 as usize].clone()), MeshMaterial3d(mats.surface(Surface::Matte)), Transform::IDENTITY, range));
        } else if hung && d > KEEP * KEEP {
            commands.entity(e).despawn_related::<Children>();
        }
    }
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

    /// [r45-polish] Bikes left without a rack stand side by side, none in
    /// another, in whoever sits there or on a wall: here a dozen of them all
    /// left on one point, a towel beside it and a terrace's edge behind it.
    #[test]
    fn a_heap_of_bikes_stands_in_rows_on_level_ground() {
        let terrace = |p: SVec2| if p.x > 2.0 { 4.0 } else if p.x > 1.4 { (p.x - 1.4) / 0.6 * 4.0 } else { 0.0 };
        let towel = SVec2::new(-1.6, 0.4);
        for along in [SVec2::X, SVec2::from_angle(1.1), SVec2::Y] {
            let mut there: Vec<[SVec2; 2]> = Vec::new();
            for _ in 0..12 {
                let spots = (-4..=4).flat_map(|i| (-8..=8).map(move |j| (i as f32 * BIKE[0], j as f32 * BIKE[1]))).map(|(a, c)| (a.hypot(c), along * a + along.perp() * c)).collect();
                let q = stand_near(SVec2::new(1.7, 0.0), along, spots, terrace, |q| q.distance(towel) > 1.5 && !there.iter().any(|o| clash([q, along], *o))).expect("room for one more");
                assert!([0.0, 4.0].contains(&terrace(q)), "in the air at {q}");
                there.push([q, along]);
            }
            for (i, a) in there.iter().enumerate() {
                assert!(there[i + 1..].iter().all(|b| a[0].distance(b[0]) > 0.6), "two in one another: {there:?}");
            }
        }
    }

    /// In a city: bikes left at a door stand along the curb before it, clear of
    /// the road, the houses, the racks and each other.
    #[test]
    fn bikes_left_at_a_door_stand_along_the_curb() {
        let mut w = nd_sim::World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let empty: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
        w.refresh_bike_racks();
        let mut ground = Ground::default();
        ground.refresh(&w, 0);
        let (mut stood, mut left) = (0, 0);
        for l in ground.lots.clone().into_iter().step_by(5).take(30) {
            let door = w.lots[l].entrance();
            let mut there: Vec<[SVec2; 2]> = Vec::new();
            for k in 0..8 {
                left += 1;
                let Some(s) = ground.stand(&w, door + SVec2::from_angle(k as f32) * 1.3, &there) else { continue };
                assert!(!there.iter().any(|o| clash(s, *o)), "in another");
                assert!(!w.roads.on_asphalt(s[0]) && s[0].distance(door) < 22.0, "{} from the door", s[0].distance(door));
                assert!(!ground.lots.iter().any(|o| point_in_polygon(s[0], &w.lots[*o].polygon)), "in a house");
                assert!(clear_of(&ground.keep, s[0], 0.3), "in a rack");
                there.push(s);
                stood += 1;
            }
        }
        assert!(stood * 10 > left * 7, "{stood} of {left} found room");
    }

    /// [r45-polish] Bikes locked to poles stand where the eye is near, a few
    /// more each frame, the nearest first, and are let go when it is far.
    #[test]
    fn bikes_at_poles_come_with_the_eye() {
        use nd_sim::bike_parking::{BikeSpot, ParkedBike};
        let mut sim = Sim::new();
        *sim.world = nd_sim::World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut sim.world);
        let seg = sim.world.roads.segments.iter().position(|s| s.alive && s.is_street() && !s.bridge && !s.viaduct && !s.tunnel).expect("a street");
        let (a, b) = sim.world.roads.segment_points(nd_sim::SegmentId(seg as u32));
        let mid = (a + b) * 0.5;
        for k in 0..40u64 {
            let p = if k < 30 { mid + SVec2::from_angle(k as f32) * (k as f32 * 2.0) } else { SVec2::splat(5000.0 + k as f32) };
            sim.world.vehicles.bikes.bikes.insert(slotmap::KeyData::from_ffi((1 << 32) | (k + 1)).into(), ParkedBike { at: BikeSpot::Pole(p), since: 0 });
        }
        let eye = Vec3::new(mid.x, sim.world.ground_height(mid) + 1.7, mid.y);
        // (The game clears it when everything has been drawn once.)
        sim.full_rebuild = false;
        let mut app = App::new();
        app.insert_resource(sim).add_systems(Update, sync_pole_bikes);
        let cam = app.world_mut().spawn((OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 10.0, lift: 0.0 }, GlobalTransform::from_translation(eye))).id();
        let stand = |app: &mut App, at: Vec3, frames: usize| {
            *app.world_mut().get_mut::<GlobalTransform>(cam).unwrap() = GlobalTransform::from_translation(at);
            (0..frames).for_each(|_| app.update());
            let mut q = app.world_mut().query_filtered::<&Transform, With<Parked>>();
            q.iter(app.world()).map(|t| t.translation.distance(eye)).collect::<Vec<f32>>()
        };
        let first = stand(&mut app, eye, 1);
        assert!((1..=STAND_UP).contains(&first.len()), "{} at once", first.len());
        let near = stand(&mut app, eye, 6);
        assert!(near.len() > first.len() && near.iter().all(|d| *d < 100.0), "{first:?}, then {near:?}");
        // (The first were left 0 to 14 m away, the others up to 58 m.)
        let most = |d: &[f32]| d.iter().copied().fold(0.0, f32::max);
        assert!(most(&first) < most(&near) - 10.0, "{first:?}, then {near:?}");
        assert_eq!(stand(&mut app, eye, 6).len(), near.len(), "more after all were looked at");
        assert!(stand(&mut app, eye + Vec3::Y * 1500.0, 1).is_empty(), "drawn for an eye far above");
        assert_eq!(stand(&mut app, eye, 6).len(), near.len(), "as many as before");
    }

    /// [r45-polish] A building's own bike is one like those at the racks: the
    /// coarse mesh of the color nearest its own, and the rider's hung on it
    /// beside the eye. (They were in the building's mesh, coarse from a pace
    /// away.)
    #[test]
    fn a_buildings_bikes_are_like_the_others() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>().init_asset::<Image>().init_asset::<StandardMaterial>().init_asset::<super::super::lights::WindowMaterial>();
        app.insert_resource(Materials { surfaces: vec![default(); Surface::ALL.len()], ..Materials::for_test(default(), default()) });
        app.add_systems(Update, (dress_bikes, close_bikes).chain());
        app.world_mut().spawn((OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 10.0, lift: 0.0 }, GlobalTransform::from_xyz(0.0, 1.7, 0.0)));
        let bikes = [5.0f32, 60.0].map(|x| app.world_mut().spawn(left(&nd_procgen::LeftBike { at: Vec3::new(x, 0.0, 0.0), yaw: 0.7, frame: [0.55, 0.1, 0.08] })).id());
        app.update();
        app.update();
        let w = app.world();
        for (e, near) in bikes.into_iter().zip([true, false]) {
            assert!(w.get::<Mesh3d>(e).is_some() && w.get::<bevy::camera::visibility::VisibilityRange>(e) == Some(&coarse_range()));
            assert_eq!(w.get::<Children>(e).map_or(0, |c| c.len()), usize::from(near));
            assert_eq!(w.get::<Parked>(e).map(|p| p.0), Some(0), "red as it was");
            let ahead = w.get::<Transform>(e).unwrap().rotation * Vec3::Z;
            assert!(ahead.distance(Vec3::new(0.7f32.cos(), 0.0, 0.7f32.sin())) < 1e-4);
        }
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
