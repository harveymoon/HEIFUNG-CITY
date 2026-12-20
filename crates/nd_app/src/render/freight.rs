//! [r4] (K33) Rail freight in containers: the standard ISO boxes on the
//! freight wagons, and the freight yards' gantry cranes lifting them off
//! and on, box by box, from what the train really carries
//! (`nd_sim::rail::BoxLoad`).
//!
//! Each box is one entity (its surfaces children of it) with a mesh from
//! [`ContainerMeshes`], built once per kind and paint from
//! `nd_procgen::container_geometry`, so the boxes on the trains are the
//! same model as the yards', the hubs' and the stacks homes'. The crane is
//! a bridge on the yard's runway beams (drawn by the yard itself), a
//! trolley and a spreader on its cables, parked at the platform's end
//! while no train stands there.

use super::*;
use nd_sim::rail::{BoxKind, BoxLoad, Lift};

/// Paints of each box size and kind kept as meshes (seeds fold into these).
const PAINTS: u32 = 30;
/// Deck height of a container flat (the wagon's) and the apron.
const DECK_Y: f32 = 0.3 + 1.25;
const APRON_Y: f32 = 0.3;
/// Underside of a box on the spreader at the top of its lift.
const LIFT_Y: f32 = 5.3;

/// Meshes of the standard box, per (forty-foot, kind, paint).
#[derive(Resource, Default)]
pub(super) struct ContainerMeshes {
    map: HashMap<(bool, u8, u32), Vec<(Surface, Handle<Mesh>)>>,
}

impl ContainerMeshes {
    pub(super) fn get(&mut self, meshes: &mut Assets<Mesh>, pal: &nd_procgen::Palette, forty: bool, kind: BoxKind, seed: u32) -> Vec<(Surface, Handle<Mesh>)> {
        let look = nd_procgen::BoxLook::of(kind);
        let key = (forty && kind != BoxKind::Tank, kind as u8, seed % PAINTS);
        self.map
            .entry(key)
            .or_insert_with(|| {
                let g = nd_procgen::container_geometry(key.0, look, key.2 as u64 * 7919 + 13, 0.25 + 0.4 * ((key.2 % 5) as f32 / 4.0), pal);
                g.iter().filter(|(_, m)| !m.positions.is_empty()).map(|(s, m)| (s, meshes.add(shared_mesh(m, true)))).collect()
            })
            .clone()
    }
}

/// Spawn one box: a parent carrying the transform, its surfaces as children.
pub(super) fn spawn_box(commands: &mut Commands, mats: &Materials, parts: &[(Surface, Handle<Mesh>)], tag: impl Component + Clone) -> Entity {
    // Stood on the ground the trains are lifted to (`lift_movers`).
    let parent = commands.spawn((Transform::IDENTITY, Visibility::default(), tag.clone(), super::lift::Grounded)).id();
    for (s, m) in parts {
        commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(mats.surface(*s)), Transform::IDENTITY, tag.clone(), ChildOf(parent)));
    }
    parent
}

#[derive(Component, Clone)]
pub(super) struct FreightBoxTag;

#[derive(Component, Clone)]
pub(super) struct YardCraneTag;

/// What the freight renderer has spawned.
#[derive(Resource, Default)]
pub(super) struct FreightRender {
    /// Each train's boxes, by the box's seed.
    boxes: HashMap<nd_sim::TrainId, HashMap<u32, Entity>>,
    /// Each yard's cranes ([r23-trains] two, and a third for a train longer
    /// than the runway): bridge, trolley, spreader, cables.
    cranes: HashMap<nd_sim::BuildingId, Vec<[Entity; 4]>>,
    crane_meshes: Option<[Handle<Mesh>; 4]>,
    /// [r23-trains] Each dwelling freight train's crane plan for the call
    /// it makes (the yard and the stand's length tell a new call), built
    /// once per call instead of every frame.
    plans: HashMap<nd_sim::TrainId, ((nd_sim::BuildingId, u32), Vec<nd_sim::rail::CraneMove>)>,
}

/// A yard's track-side geometry in world terms.
struct Yard {
    pa: Vec2,
    along: Vec2,
    out: Vec2,
    length: f32,
    lay: nd_procgen::YardLayout,
}

fn yard_of(w: &nd_sim::World, b: nd_sim::BuildingId) -> Option<Yard> {
    let bld = w.buildings.get(b)?;
    let link = bld.rail.as_ref().filter(|l| l.kind == nd_sim::RailFacility::FreightYard)?;
    let lot = w.lots.get(bld.lot)?;
    let [pa, pb] = link.platform;
    let along = link.along();
    let out = Vec2::new(-along.y, along.x) * link.side;
    Some(Yard { pa, along, out, length: pa.distance(pb), lay: nd_procgen::yard_layout(link, &lot.polygon) })
}

impl Yard {
    /// The point `t` metres along the platform line, `off` out from it.
    fn at(&self, t: f32, off: f32) -> Vec2 {
        self.pa + self.along * t + self.out * off
    }
    fn t_of(&self, p: Vec2) -> f32 {
        (p - self.pa).dot(self.along)
    }
    /// [r23-trains] A box on its wagon, as a crane move's end.
    /// [r41-rail] (second pass) Where the wagon really stands across the
    /// yard (on a double line, its loading track: `RailLink::loading_track`).
    fn wagon_end(&self, wc: Vec2, heading: f32) -> End {
        (self.t_of(wc).clamp(0.0, self.length), (wc - self.pa).dot(self.out), DECK_Y, heading)
    }

    /// [r23-trains] A box's place in the yard's stack (where the depot draws
    /// it: the slot the sim gave it, or for an export the place it stood),
    /// as a crane move's end; the apron by the box's wagon when it has none.
    fn stack_end(&self, sim: &Sim, w: &nd_sim::World, at: nd_sim::BuildingId, b: &BoxLoad, export: bool, seen: &HashMap<nd_sim::containers::BoxId, (Vec3, f32)>) -> End {
        let spot = b.id.and_then(|id| super::carriers::in_stack(sim, at, id, export.then_some(seen)));
        match spot {
            Some((p, yaw)) => {
                let xz = Vec2::new(p.x, p.z);
                let ground = w.surface_height(xz);
                ((xz - self.pa).dot(self.along).clamp(0.0, self.length), (xz - self.pa).dot(self.out), (p.y - ground).max(APRON_Y), yaw)
            }
            None => {
                let (x, y) = self.apron(export);
                (self.length * 0.5, x, y, self.along.y.atan2(self.along.x))
            }
        }
    }

    /// Across offset of a box set down on the apron: imports by the
    /// track, exports waiting at the far edge (stacked on them when the
    /// apron is narrow).
    fn apron(&self, export: bool) -> (f32, f32) {
        let l = &self.lay;
        if !export {
            (l.apron_in + 1.4, APRON_Y)
        } else if l.apron_w >= 5.8 {
            (l.apron_in + l.apron_w - 1.4, APRON_Y)
        } else {
            (l.apron_in + 1.4, APRON_Y + nd_procgen::CONTAINER_H)
        }
    }
}

/// Where a box rides on its wagon with the train's head at `s`: centre and heading.
fn on_wagon(t: &nd_sim::Train, b: &BoxLoad, s: f32) -> (Vec2, f32) {
    let (c, heading) = t.vehicle_pose_at(b.wagon as usize, s);
    let dir = Vec2::new(heading.cos(), heading.sin());
    let off = if b.forty { 0.0 } else if b.slot == 0 { 3.1 } else { -3.1 };
    (c + dir * off, heading)
}

/// [r23-trains] One end of a crane move in the yard's terms: along the
/// platform, out from the track line, the box's floor height, its yaw.
type End = (f32, f32, f32, f32);

/// Where the box and the crane are `q` (0..1) through one move.
struct MovePose {
    box_t: f32,
    box_x: f32,
    box_y: f32,
    bridge_t: f32,
    trolley_x: f32,
    spreader_y: f32,
}

/// One crane move from `from` to `to`, the crane coming from over `prev`:
/// over to the box (bridge along the runway, trolley across), the
/// spreader down, the box hoisted clear, carried along and across, lowered
/// onto its place, the spreader raised again.
fn crane_move(q: f32, from: End, to: End, prev: End) -> MovePose {
    let ease = |x: f32| x * x * (3.0 - 2.0 * x);
    let seg = |a: f32, b: f32| ease(((q - a) / (b - a)).clamp(0.0, 1.0));
    let h = nd_procgen::CONTAINER_H;
    let top = LIFT_Y + h;
    let (ft, fx, fy, _) = from;
    let (tt, tx, ty, _) = to;
    let (pt, px, ..) = prev;
    if q < 0.15 {
        let k = seg(0.0, 0.15);
        MovePose { box_t: ft, box_x: fx, box_y: fy, bridge_t: pt + (ft - pt) * k, trolley_x: px + (fx - px) * k, spreader_y: top + 0.6 }
    } else if q < 0.3 {
        let k = seg(0.15, 0.3);
        MovePose { box_t: ft, box_x: fx, box_y: fy, bridge_t: ft, trolley_x: fx, spreader_y: top + 0.6 + (fy + h - top - 0.6) * k }
    } else if q < 0.45 {
        let y = fy + (LIFT_Y - fy) * seg(0.3, 0.45);
        MovePose { box_t: ft, box_x: fx, box_y: y, bridge_t: ft, trolley_x: fx, spreader_y: y + h }
    } else if q < 0.7 {
        let k = seg(0.45, 0.7);
        let (t, x) = (ft + (tt - ft) * k, fx + (tx - fx) * k);
        MovePose { box_t: t, box_x: x, box_y: LIFT_Y, bridge_t: t, trolley_x: x, spreader_y: top }
    } else if q < 0.88 {
        let y = LIFT_Y + (ty - LIFT_Y) * seg(0.7, 0.88);
        MovePose { box_t: tt, box_x: tx, box_y: y, bridge_t: tt, trolley_x: tx, spreader_y: y + h }
    } else {
        let k = seg(0.88, 1.0);
        MovePose { box_t: tt, box_x: tx, box_y: ty, bridge_t: tt, trolley_x: tx, spreader_y: ty + h + (top + 0.6 - ty - h) * k }
    }
}

fn crane_meshes(meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 4] {
    let mut unit = |size: Vec3, col: [f32; 4]| {
        let mut m = nd_procgen::MeshData::default();
        m.boxed(Vec3::ZERO, size, 0.0, col);
        meshes.add(shared_mesh(&m, true))
    };
    // A bridge girder one metre long (scaled to the span), the trolley,
    // the spreader frame and a cable one metre long (scaled to its drop).
    [
        unit(Vec3::new(1.0, 0.9, 1.2), [0.85, 0.62, 0.12, 1.0]),
        unit(Vec3::new(2.6, 1.0, 2.2), [0.32, 0.33, 0.35, 1.0]),
        unit(Vec3::new(6.2, 0.32, nd_procgen::CONTAINER_W + 0.2), [0.85, 0.62, 0.12, 1.0]),
        unit(Vec3::new(0.06, 1.0, 0.06), [0.08, 0.08, 0.09, 1.0]),
    ]
}

/// The boxes on every freight train and the cranes over every yard.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_freight(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut boxes_mesh: ResMut<ContainerMeshes>,
    mut real_mesh: ResMut<super::boxes::BoxMeshes>,
    mut state: ResMut<FreightRender>,
    stacks: Res<super::boxes::DepotBoxRender>,
    mut q: Query<&mut Transform, Or<(With<FreightBoxTag>, With<YardCraneTag>)>>,
) {
    let _t = crate::frame_stats::span("sync_freight");
    let w = &sim.world;
    if sim.full_rebuild {
        for (_, m) in state.boxes.drain() {
            for (_, e) in m {
                commands.entity(e).despawn();
            }
        }
        for (_, cranes) in state.cranes.drain() {
            for e in cranes.into_iter().flatten() {
                commands.entity(e).despawn();
            }
        }
    }
    let f = sim.frac();
    let secs = w.config.traffic_seconds_per_tick;
    // Trains gone take their boxes.
    let gone: Vec<nd_sim::TrainId> = state.boxes.keys().copied().filter(|id| !w.rail.trains.contains_key(*id)).collect();
    for id in gone {
        for (_, e) in state.boxes.remove(&id).unwrap_or_default() {
            commands.entity(e).despawn();
        }
    }
    // [r23-trains] The crane plan of each call under way, made once a call.
    state.plans.retain(|id, (k, _)| w.rail.trains.get(*id).and_then(|t| t.dwelling_at().map(|at| (at, t.dwell_total.to_bits()))) == Some(*k));
    for (tid, t) in w.rail.trains.iter().filter(|(_, t)| t.kind == nd_sim::TrainKind::Freight) {
        if let Some(at) = t.dwelling_at() {
            let cranes = yard_of(w, at).map_or(nd_sim::rail::YARD_CRANES, |y| nd_sim::rail::cranes_for(t.length(), y.length));
            state.plans.entry(tid).or_insert_with(|| ((at, t.dwell_total.to_bits()), nd_sim::rail::yard_plan(&t.boxes, cranes)));
        }
    }
    let plans = std::mem::take(&mut state.plans);
    // The crane work under way at each yard: (train, traffic seconds since
    // it drew up). [r23-trains] Each move has its crane and its time
    // (`nd_sim::rail::yard_plan`), the same plan the stand was timed by.
    let mut working: HashMap<nd_sim::BuildingId, (nd_sim::TrainId, f32)> = HashMap::new();
    for (tid, t) in w.rail.trains.iter().filter(|(_, t)| t.kind == nd_sim::TrainKind::Freight) {
        if let Some(at) = t.dwelling_at().filter(|_| t.dwell_total > 0.0) {
            let left = (t.dwell - secs * f).max(0.0);
            working.insert(at, (tid, (t.dwell_total - left).max(0.0)));
        }
    }
    // Cranes for every yard; the gone ones go.
    let yards: Vec<nd_sim::BuildingId> = w.buildings.iter().filter(|(_, b)| b.rail.as_ref().is_some_and(|l| l.kind == nd_sim::RailFacility::FreightYard)).map(|(id, _)| id).collect();
    let stale: Vec<nd_sim::BuildingId> = state.cranes.keys().copied().filter(|b| !yards.contains(b)).collect();
    for b in stale {
        for e in state.cranes.remove(&b).unwrap().into_iter().flatten() {
            commands.entity(e).despawn();
        }
    }
    let cm = state.crane_meshes.get_or_insert_with(|| crane_meshes(&mut meshes)).clone();
    for &b in &yards {
        if !state.cranes.contains_key(&b) {
            let cranes = (0..nd_sim::rail::YARD_CRANES_MAX).map(|_| [0, 1, 2, 3].map(|k| commands.spawn((Mesh3d(cm[k].clone()), MeshMaterial3d(mats.surface(Surface::Metal)), Transform::IDENTITY, YardCraneTag, super::lift::Grounded)).id())).collect();
            state.cranes.insert(b, cranes);
        }
    }

    // Each freight train's boxes.
    for (tid, t) in w.rail.trains.iter().filter(|(_, t)| t.kind == nd_sim::TrainKind::Freight) {
        let s = t.prev_s + (t.s - t.prev_s) * f;
        let ents = state.boxes.entry(tid).or_default();
        let live: Vec<u32> = t.boxes.iter().map(|b| b.seed).collect();
        ents.retain(|seed, e| {
            let keep = live.contains(seed);
            if !keep {
                commands.entity(*e).despawn();
            }
            keep
        });
        let day = w.clock.day() as i64;
        for b in &t.boxes {
            if !ents.contains_key(&b.seed) {
                // [K34] A box with a record is drawn as it is, its number on close up.
                let face = b.id.and_then(|id| w.containers.boxes.get(id).map(|r| r.face(id, day)));
                let e = match face {
                    Some(f) => {
                        let parts = real_mesh.get(&mut meshes, &assets.palette, &f);
                        super::boxes::spawn_real_box(&mut commands, &mats, &parts, Transform::IDENTITY, super::boxes::BoxTag { id: f.id, face: f, offset: Vec3::ZERO }, super::lift::Grounded, FreightBoxTag)
                    }
                    None => {
                        let parts = boxes_mesh.get(&mut meshes, &assets.palette, b.forty, b.kind, b.seed);
                        spawn_box(&mut commands, &mats, &parts, FreightBoxTag)
                    }
                };
                ents.insert(b.seed, e);
            }
        }
        let yard = t.dwelling_at().and_then(|at| yard_of(w, at).map(|y| (at, y)));
        let elapsed = yard.as_ref().and_then(|(at, _)| working.get(at)).filter(|(id, _)| *id == tid).map_or(0.0, |x| x.1);
        let plan: &[nd_sim::rail::CraneMove] = if yard.is_some() { plans.get(&tid).map_or(&[], |p| &p.1) } else { &[] };
        for (i, b) in t.boxes.iter().enumerate() {
            let Some(&e) = ents.get(&b.seed) else { continue };
            let Ok(mut tf) = q.get_mut(e) else { continue };
            let (wc, heading) = on_wagon(t, b, s);
            let mv = plan.iter().find(|m| m.box_index == i);
            let (pos, y, yaw) = match (b.lift, &yard, mv) {
                (Lift::Off(_) | Lift::On(_), Some((at, yd)), Some(m)) => {
                    let export = matches!(b.lift, Lift::On(_));
                    let wagon = yd.wagon_end(wc, heading);
                    let stack = yd.stack_end(&sim, w, *at, b, export, &stacks.seen);
                    let (from, to) = if export { (stack, wagon) } else { (wagon, stack) };
                    let qq = ((elapsed - m.start) / (m.end - m.start)).clamp(0.0, 1.0);
                    let mvp = crane_move(qq, from, to, from);
                    // Turned from the pick's heading to the set-down's as it travels.
                    let k = ((qq - 0.45) / 0.25).clamp(0.0, 1.0);
                    let yaw = from.3 + wrap_angle(to.3 - from.3) * k;
                    (yd.at(mvp.box_t, mvp.box_x), mvp.box_y, yaw)
                }
                _ => (wc, DECK_Y, heading),
            };
            tf.translation = Vec3::new(pos.x, y, pos.y);
            tf.rotation = Quat::from_rotation_y(-yaw);
        }
    }

    // The cranes: each at work over the box it is moving, else waiting
    // over the last one it set down (or parked at its end of the runway).
    for &b in &yards {
        let Some(yd) = yard_of(w, b) else { continue };
        let Some(cranes) = state.cranes.get(&b) else { continue };
        let top = LIFT_Y + nd_procgen::CONTAINER_H;
        let work = working.get(&b).and_then(|&(tid, el)| w.rail.trains.get(tid).map(|t| (t, el)));
        let plan: &[nd_sim::rail::CraneMove] = working.get(&b).and_then(|(tid, _)| plans.get(tid)).map_or(&[], |p| &p.1);
        for (c, ents) in cranes.iter().enumerate() {
            // Parked: crane 0 at the far end, crane 1 at the near end, and
            // [r23-trains] (third pass) the third, which works the back of
            // a train longer than the runway, just past the near end.
            let park_t = match c {
                0 => (yd.length - 8.0).max(0.0),
                1 => yd.length.min(8.0),
                _ => -14.0,
            };
            let parked = (park_t, yd.lay.apron_in + 1.4, top + 0.6 - nd_procgen::CONTAINER_H, 0.0);
            let mut pose = (park_t, yd.lay.apron_in + 1.4, top + 0.6);
            if let Some((t, el)) = work {
                let s_now = t.prev_s + (t.s - t.prev_s) * f;
                let end_of = |m: &nd_sim::rail::CraneMove| {
                    let bx = &t.boxes[m.box_index];
                    let export = matches!(bx.lift, Lift::On(_));
                    let (wc, h) = on_wagon(t, bx, s_now);
                    let wagon = yd.wagon_end(wc, h);
                    let stack = yd.stack_end(&sim, w, b, bx, export, &stacks.seen);
                    if export { (stack, wagon) } else { (wagon, stack) }
                };
                let mine: Vec<&nd_sim::rail::CraneMove> = plan.iter().filter(|m| m.crane == c).collect();
                // The move under way, else the last one done, else the first to come.
                let cur = mine.iter().find(|m| el >= m.start && el < m.end).or_else(|| mine.iter().rev().find(|m| el >= m.end)).or(mine.first());
                if let Some(m) = cur {
                    let (from, to) = end_of(m);
                    let prev = mine.iter().rev().find(|p| p.end <= m.start + 1e-3).map(|p| end_of(p).1).unwrap_or(parked);
                    let qq = ((el - m.start) / (m.end - m.start)).clamp(0.0, 1.0);
                    let mvp = crane_move(qq, from, to, prev);
                    pose = (mvp.bridge_t, mvp.trolley_x, mvp.spreader_y);
                }
            }
            let (bt, tx, sy) = pose;
            place_crane(&yd, ents, bt.clamp(park_t.min(0.0), yd.length), tx, sy, &mut q);
        }
    }
    state.plans = plans;
}

/// [r23-trains] Set one crane's bridge across the runways at `bt` along
/// the yard, its trolley `tx` out from the track line, its spreader at `sy`.
fn place_crane(yd: &Yard, ents: &[Entity; 4], bt: f32, tx: f32, sy: f32, q: &mut Query<&mut Transform, Or<(With<FreightBoxTag>, With<YardCraneTag>)>>) {
    let yaw = yd.along.y.atan2(yd.along.x);
    let rot = Quat::from_rotation_y(-yaw);
    let ry = nd_procgen::YARD_RUNWAY_Y + 0.65;
    let near = yd.at(bt, yd.lay.near_off);
    let far = yd.at(bt, yd.lay.far_off);
    let span = near.distance(far) + 1.0;
    let mid = (near + far) * 0.5;
    let across = Quat::from_rotation_y(-(yd.out.y.atan2(yd.out.x)));
    if let Ok(mut tf) = q.get_mut(ents[0]) {
        *tf = Transform::from_xyz(mid.x, ry, mid.y).with_rotation(across).with_scale(Vec3::new(span, 1.0, 1.0));
    }
    let tp = yd.at(bt, tx);
    if let Ok(mut tf) = q.get_mut(ents[1]) {
        *tf = Transform::from_xyz(tp.x, ry + 0.9, tp.y).with_rotation(rot);
    }
    if let Ok(mut tf) = q.get_mut(ents[2]) {
        *tf = Transform::from_xyz(tp.x, sy + 0.16, tp.y).with_rotation(rot);
    }
    let drop = (ry + 0.4 - sy).max(0.1);
    if let Ok(mut tf) = q.get_mut(ents[3]) {
        *tf = Transform::from_xyz(tp.x, sy + drop * 0.5 + 0.3, tp.y).with_scale(Vec3::new(1.0, drop, 1.0));
    }
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let a = a.rem_euclid(tau);
    if a > std::f32::consts::PI { a - tau } else { a }
}

