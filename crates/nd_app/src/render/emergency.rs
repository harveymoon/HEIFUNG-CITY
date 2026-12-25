//! Emergency visuals: the units standing on scene or on their beat, the fire
//! engines' ladders, what burns (drawn by `flames`), and rubble on burned
//! lots. A unit that drives is a car on the road and drawn with them
//! (`vehicles::unit_model`), its warning lamps switched like theirs
//! (`switch_lamps`).

use super::close_cars::Aboard;
use super::switch_lamps::LampOf;
use super::*;
use nd_sim::services::{UnitKind, UnitState};
use nd_sim::UnitId;

#[derive(Component)]
pub(super) struct EmergencyTag;

/// Meshes and materials made on first use.
pub(super) struct EmergencyAssets {
    rubble: Handle<Mesh>,
    /// [fire-scene] The fire engine's aerial ladder: turntable, the four
    /// nested sections (widest first), an outrigger beam and its jack.
    turntable: Handle<Mesh>,
    sections: [Handle<Mesh>; LADDER_SECTIONS],
    beam: Handle<Mesh>,
    jack: Handle<Mesh>,
    steel: Handle<StandardMaterial>,
}

use crate::fire_scene::{engine_scene, LadderPose, LADDER_PIVOT, LADDER_SECTION, LADDER_SECTIONS};
use nd_procgen::vehicles::ENGINE_DECK;

/// [fire-scene] A part of an engine's ladder rig.
#[derive(Component)]
pub(super) struct RigPart;

/// [fire-scene] An engine's ladder and outriggers: children of its body,
/// posed from `fire_scene::engine_scene` (stowed while it drives).
struct Rig {
    /// The body it is on: a car's on the road, the unit's own while it
    /// stands. Another body, another rig.
    on: Entity,
    turntable: Entity,
    boom: Entity,
    sections: [Entity; LADDER_SECTIONS],
    /// Front left, front right, back left, back right.
    beams: [Entity; 4],
    jacks: [Entity; 4],
}

/// Where the outriggers sit along the truck (between the pump and the rear
/// wheels, and right behind those), and how far each slides out.
const OUTRIGGER_X: [f32; 2] = [0.55, -3.45];
const OUTRIGGER_SIDES: [f32; 4] = [1.0, -1.0, 1.0, -1.0];
const OUTRIGGER_REACH: f32 = 1.3;
/// Their height over the road.
const OUTRIGGER_Y: f32 = 0.56;

#[derive(Default)]
pub(super) struct EmergencyState {
    /// The units standing: body and lamps.
    units: HashMap<UnitId, [Entity; 2]>,
    rigs: HashMap<UnitId, Rig>,
    rubble: HashMap<LotId, Entity>,
}

fn make_assets(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> EmergencyAssets {
    let turntable = meshes.add(super::shared_mesh(&turntable_mesh(), false));
    let sections = std::array::from_fn(|k| meshes.add(super::shared_mesh(&ladder_mesh(k), false)));
    // An outrigger beam along +z (scaled to its reach) and a jack hanging
    // down from y = 0 (scaled to the ground), striped red and white.
    let beam = {
        let mut m = MeshData::default();
        m.boxed(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.22, 0.18, 1.0), 0.0, STEEL);
        for (i, z) in [0.84f32, 0.90, 0.96].into_iter().enumerate() {
            m.boxed(Vec3::new(0.0, 0.0, z), Vec3::new(0.226, 0.186, 0.055), 0.0, if i == 1 { [0.85, 0.85, 0.83, 1.0] } else { RED });
        }
        meshes.add(super::shared_mesh(&m, false))
    };
    let jack = {
        let mut m = MeshData::default();
        m.cylinder_capped(SVec2::ZERO, 0.075, 0.075, -0.55, 0.09, 14, false, true, RED);
        m.cylinder(SVec2::ZERO, 0.05, 0.05, -0.93, -0.55, 14, [0.62, 0.63, 0.65, 1.0]);
        m.cylinder_capped(SVec2::ZERO, 0.25, 0.23, -1.0, -0.93, 16, false, true, [0.20, 0.20, 0.21, 1.0]);
        meshes.add(super::shared_mesh(&m, false))
    };
    let steel = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.4, metallic: 0.55, ..default() });
    let rubble = {
        let mut m = MeshData::default();
        let pieces = [(0.0f32, 0.0f32, 1.0f32, 0.0f32), (0.3, 0.25, 0.6, 0.4), (-0.3, 0.2, 0.7, 1.1), (0.25, -0.3, 0.5, 0.8), (-0.25, -0.25, 0.8, 2.0), (0.0, 0.38, 0.4, 0.3), (0.4, -0.05, 0.45, 1.6)];
        for (x, z, s, yaw) in pieces {
            m.boxed(Vec3::new(x, s * 0.15, z), Vec3::new(s * 0.45, s * 0.3, s * 0.3), yaw, [0.16, 0.15, 0.14, 1.0]);
        }
        m.boxed(Vec3::new(0.0, 0.02, 0.0), Vec3::new(1.4, 0.04, 1.4), 0.0, [0.07, 0.07, 0.07, 1.0]);
        meshes.add(super::shared_mesh(&m, true))
    };
    EmergencyAssets { rubble, turntable, sections, beam, jack, steel }
}

const STEEL: [f32; 4] = [0.62, 0.63, 0.65, 1.0];
const RED: [f32; 4] = [0.46, 0.018, 0.013, 1.0];

/// [r45-cars] The aerial ladder's turntable around its own middle, standing
/// on the engine's deck: a round base, the frame the ladder hinges in with
/// its rams, and the operator's seat behind their levers on the left.
fn turntable_mesh() -> MeshData {
    let mut m = MeshData::default();
    let dark = [0.06, 0.06, 0.065, 1.0];
    m.cylinder_capped(SVec2::ZERO, 0.86, 0.86, 0.0, 0.10, 32, false, true, dark);
    m.cylinder_capped(SVec2::ZERO, 0.74, 0.70, 0.10, 0.22, 32, false, true, STEEL);
    let hinge = LADDER_PIVOT[1] - ENGINE_DECK;
    for z in [-0.60f32, 0.60] {
        // A cheek plate up to the hinge, and its pin.
        for (a, b, w) in [(Vec3::new(-0.42, 0.22, z), Vec3::new(-0.06, hinge, z), 0.10), (Vec3::new(0.34, 0.22, z), Vec3::new(0.02, hinge, z), 0.10)] {
            m.beam(a, b, w, RED);
        }
        m.boxed(Vec3::new(-0.04, 0.27, z), Vec3::new(0.92, 0.10, 0.09), 0.0, RED);
        m.tube_capped(Vec3::new(0.0, hinge, z - 0.07), Vec3::new(0.0, hinge, z + 0.07), 0.065, 12, true, true, STEEL);
        // The ram that raises it.
        m.tube_capped(Vec3::new(0.62, 0.16, z * 0.62), Vec3::new(0.95, 0.24, z * 0.62), 0.055, 12, true, true, dark);
    }
    // The operator's stand: a floor with a rail, a seat, a panel of levers.
    let (x, z) = (-0.10, -0.87);
    m.boxed(Vec3::new(x, 0.10, z), Vec3::new(0.95, 0.04, 0.40), 0.0, dark);
    m.boxed(Vec3::new(x - 0.26, 0.46, z), Vec3::new(0.38, 0.07, 0.34), 0.0, dark);
    m.boxed(Vec3::new(x - 0.45, 0.72, z), Vec3::new(0.07, 0.48, 0.32), 0.0, dark);
    m.cylinder(SVec2::new(x - 0.26, z), 0.04, 0.04, 0.12, 0.43, 10, STEEL);
    m.boxed(Vec3::new(x + 0.34, 0.50, z), Vec3::new(0.16, 0.76, 0.36), 0.0, RED);
    m.boxed(Vec3::new(x + 0.31, 0.90, z), Vec3::new(0.24, 0.05, 0.38), 0.0, dark);
    for k in 0..4 {
        let at = Vec3::new(x + 0.25, 0.92, z - 0.12 + k as f32 * 0.08);
        m.tube_capped(at, at + Vec3::new(-0.03, 0.14, 0.0), 0.010, 6, false, true, STEEL);
    }
    let rail = [Vec3::new(x + 0.44, 1.0, z - 0.19), Vec3::new(x - 0.46, 1.0, z - 0.19)];
    m.tube(rail[0], rail[1], 0.018, 8, STEEL);
    for p in rail {
        m.tube(Vec3::new(p.x, 0.10, p.z), p, 0.018, 8, STEEL);
    }
    m
}

/// [r45-cars] Section `k` of the ladder along +x from the hinge: two lattice
/// girders with the rungs between them; the last one carries the water
/// cannon and a step to stand on.
fn ladder_mesh(k: usize) -> MeshData {
    let mut m = MeshData::default();
    let (half, len) = (0.48 - 0.06 * k as f32, LADDER_SECTION);
    let (lo, hi) = (-0.13f32, 0.19 - 0.02 * k as f32);
    let n = 14;
    let step = len / n as f32;
    for z in [-half, half] {
        m.boxed(Vec3::new(len * 0.5, lo, z), Vec3::new(len, 0.075, 0.045), 0.0, STEEL);
        m.boxed(Vec3::new(len * 0.5, hi, z), Vec3::new(len, 0.045, 0.045), 0.0, STEEL);
        for i in 0..=n {
            let x = (i as f32 * step).clamp(0.03, len - 0.03);
            m.tube(Vec3::new(x, lo, z), Vec3::new(x, hi, z), 0.013, 6, STEEL);
            if i < n {
                let (a, b) = if i % 2 == 0 { (lo, hi) } else { (hi, lo) };
                m.tube(Vec3::new(x, a, z), Vec3::new(((i + 1) as f32 * step).min(len - 0.03), b, z), 0.011, 6, STEEL);
            }
        }
        // A red strip along the outside of the widest one.
        if k == 0 {
            m.boxed(Vec3::new(len * 0.5, lo, z + 0.024 * z.signum()), Vec3::new(len, 0.040, 0.006), 0.0, RED);
        }
    }
    let rungs = (len / 0.30) as usize;
    for r in 0..rungs {
        let x = 0.15 + r as f32 * 0.30;
        m.tube(Vec3::new(x, lo + 0.01, -half), Vec3::new(x, lo + 0.01, half), 0.017, 8, STEEL);
    }
    if k == LADDER_SECTIONS - 1 {
        let dark = [0.06, 0.06, 0.065, 1.0];
        m.boxed(Vec3::new(len - 0.40, lo - 0.05, 0.0), Vec3::new(0.80, 0.03, half * 2.0 + 0.06), 0.0, dark);
        m.tube(Vec3::new(0.4, lo - 0.05, 0.0), Vec3::new(len - 0.1, lo - 0.05, 0.0), 0.040, 10, STEEL);
        m.tube_capped(Vec3::new(len - 0.12, lo - 0.05, 0.0), Vec3::new(len + 0.02, 0.10, 0.0), 0.050, 10, true, true, RED);
        m.tube_capped(Vec3::new(len + 0.02, 0.10, 0.0), Vec3::new(len + 0.42, 0.16, 0.0), 0.040, 10, true, true, [0.55, 0.40, 0.12, 1.0]);
        for z in [-half - 0.08, half + 0.08] {
            m.boxed(Vec3::new(len - 0.06, hi - 0.02, z), Vec3::new(0.10, 0.13, 0.13), 0.0, dark);
        }
    }
    m
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_emergency(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    mats: Res<Materials>,
    game: Res<GameAssets>,
    state: Res<RenderState>,
    mut vr: ResMut<VehicleRender>,
    mut stage: ResMut<flames::Stage>,
    mut assets: Local<Option<EmergencyAssets>>,
    mut es: Local<EmergencyState>,
    lifted: super::LiftedNow,
    mut q: Query<(&mut Transform, &mut Visibility), With<EmergencyTag>>,
    mut parts: Query<&mut Transform, (With<RigPart>, Without<EmergencyTag>)>,
) {
    let _t = crate::frame_stats::span("sync_emergency");
    let w = &sim.world;
    let s = &w.services;
    if sim.full_rebuild {
        for (_, ents) in es.units.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
        es.rigs.clear();
        for (_, e) in es.rubble.drain() {
            commands.entity(e).despawn();
        }
    }
    if s.units.is_empty() && es.units.is_empty() && s.incidents.is_empty() && s.rubble.is_empty() && es.rubble.is_empty() {
        return;
    }
    let a = assets.get_or_insert_with(|| make_assets(&mut meshes, &mut materials));
    let f = sim.frac();

    // Units out of the station and not driving: on scene, on their beat.
    let lifted = lifted.get();
    let mut out: HashSet<UnitId> = HashSet::new();
    for (uid, u) in s.units.iter() {
        let driving = u.car.and_then(|c| state.cars.get(&c)).map(|e| e[0]);
        // [r18-ferries] And in a terminal's lanes for the car ferry.
        let in_lanes = || w.ports.car_queue.iter().any(|q| !q.aboard && matches!(q.who, nd_sim::ports::Crossing::Unit { unit, .. } if unit == uid));
        let stands = u.car.is_none_or(|c| !w.traffic.cars.contains_key(c)) && (matches!(u.state, UnitState::OnScene | UnitState::Patrol) || in_lanes());
        if stands {
            out.insert(uid);
            let (pos, heading) = crate::fire_scene::unit_pose(w, uid, f).unwrap_or((u.pos, u.heading));
            let model = unit_model(u.kind);
            let (y, slope) = super::lift::stance(pos, heading, &vr.gear_of(&model), |p| nd_procgen::drawn_ground::lie(w, p));
            let y = y + 0.05 + if lifted.unit == Some(uid) { super::SELECTED_LIFT } else { 0.0 };
            let pose = Transform::from_translation(Vec3::new(pos.x, y, pos.y)).with_rotation(Quat::from_rotation_y(-heading) * Quat::from_rotation_z(slope));
            match es.units.get(&uid) {
                Some(ents) => {
                    for e in ents {
                        if let Ok((mut tf, _)) = q.get_mut(*e) {
                            tf.set_if_neq(pose);
                        }
                    }
                }
                None if !vr.ready(&sim, &mut meshes, &model, &game.palette) => {}
                None => {
                    let v = vr.variant(&mut meshes, &model, &game.palette);
                    let body = v.spawn_body(&mut commands, vr.paint(), (pose, NotShadowCaster, EmergencyTag, SelfLifted, super::focus::UnitTag, Aboard::Unit(uid)));
                    let lights = v.spawn_lights(&mut commands, mats.glow(), (pose, NotShadowCaster, NotShadowReceiver, EmergencyTag, SelfLifted, super::focus::UnitTag));
                    v.spawn_lamps(&mut commands, mats.glow(), body, LampOf::Unit(uid));
                    // [layers] The Crime layer lights the police up (`focus`).
                    if u.kind == UnitKind::PoliceCar {
                        for e in [body, lights] {
                            commands.entity(e).insert(super::focus::PoliceTag);
                        }
                    }
                    es.units.insert(uid, [body, lights]);
                }
            }
        }
        // [fire-scene] An engine's ladder, on whichever body it has now: up
        // with the legs down at a fire.
        if u.kind != UnitKind::FireEngine {
            continue;
        }
        let on = if stands { es.units.get(&uid).map(|e| e[0]) } else { driving };
        if es.rigs.get(&uid).map(|r| r.on) != on {
            if let Some(old) = es.rigs.remove(&uid) {
                for e in [old.turntable].into_iter().chain(old.beams).chain(old.jacks) {
                    commands.entity(e).try_despawn();
                }
            }
            if let Some(body) = on {
                es.rigs.insert(uid, spawn_rig(&mut commands, a, body));
            }
        }
        if let Some(rig) = es.rigs.get(&uid) {
            let pose = engine_scene(w, uid, f, &game.rules, &sim.building_tops).map_or_else(LadderPose::stowed, |s| s.ladder);
            pose_rig(rig, &pose, &mut parts);
        }
    }
    es.units.retain(|uid, ents| {
        let keep = out.contains(uid);
        if !keep {
            for e in ents {
                commands.entity(*e).despawn();
            }
        }
        keep
    });
    es.rigs.retain(|uid, _| s.units.contains_key(*uid));

    // Fires, on the roof as drawn (a style's tower can rise well above its
    // stories' height).
    // [r34-wild] A brush fire is drawn over its cells (`wild`), not on the
    // campground it started from.
    let on_scene = |i: &nd_sim::services::Incident| i.stage == nd_sim::services::Stage::OnScene;
    for i in s.active().filter(|i| i.kind == nd_sim::services::IncidentKind::Fire && i.intensity > 0.0 && i.afloat.is_none() && !i.wildfire) {
        let Some(lot) = w.buildings.get(i.building).and_then(|b| w.lots.get(b.lot)) else { continue };
        // [r45-fire] (Over that roof, not the middle of the lot.)
        let (at, over, yaw) = match sim.building_tops.roof(w, i.building) {
            Some((r, up)) => (Vec3::new(r.at.x, up, r.at.y), r.size, -r.turn.to_angle()),
            None => (Vec3::new(lot.center.x, lie_height(w, lot.center) + sim.building_tops.height(w, i.building, &game.rules), lot.center.y), SVec2::splat(lot.area().sqrt() * 0.6), 0.0),
        };
        stage.blaze(at, over, yaw, i.intensity, on_scene(i), i.id);
    }
    // [r18-eboats] Fires aboard the residents' boats, where they lie.
    for (bt, iid, k) in s.boat_fires() {
        let Some(b) = w.boats.boats.get(bt) else { continue };
        let ((at, dir), (long, wide)) = (b.drawn(f), (b.kind.size().0, b.kind.size().1));
        stage.blaze(Vec3::new(at.x, nd_sim::landscape::WATER_LEVEL + 1.0, at.y), SVec2::new(long * 0.8, wide), -dir.to_angle(), k, s.incident(iid).is_some_and(on_scene), iid);
    }

    // Rubble on burned lots that nothing has replaced yet.
    let piles: Vec<(LotId, SVec2)> = s.rubble.iter().filter(|r| w.lots.get(r.0).is_some_and(|l| l.building.is_none())).map(|r| (r.0, r.1)).collect();
    let keep: HashSet<LotId> = piles.iter().map(|p| p.0).collect();
    let stale: Vec<LotId> = es.rubble.keys().copied().filter(|l| !keep.contains(l)).collect();
    for l in stale {
        if let Some(e) = es.rubble.remove(&l) {
            commands.entity(e).despawn();
        }
    }
    for (lid, at) in piles {
        if es.rubble.contains_key(&lid) {
            continue;
        }
        let size = w.lots.get(lid).map_or(8.0, |l| (l.area().sqrt() * 0.7).clamp(4.0, 30.0));
        let e = commands.spawn((Mesh3d(a.rubble.clone()), MeshMaterial3d(mats.surface(Surface::Concrete)), Transform::from_translation(Vec3::new(at.x, 0.0, at.y)).with_scale(Vec3::new(size, size * 0.4, size)), EmergencyTag, Grounded)).id();
        es.rubble.insert(lid, e);
    }
}

/// [fire-scene] An engine's ladder and outriggers, as children of its body.
fn spawn_rig(commands: &mut Commands, a: &EmergencyAssets, body: Entity) -> Rig {
    let part = |commands: &mut Commands, mesh: &Handle<Mesh>, parent: Entity, tf: Transform| commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(a.steel.clone()), tf, NotShadowCaster, RigPart, ChildOf(parent))).id();
    let turntable = part(commands, &a.turntable, body, Transform::from_xyz(LADDER_PIVOT[0], ENGINE_DECK, LADDER_PIVOT[2]));
    let boom = commands.spawn((Transform::from_xyz(0.0, LADDER_PIVOT[1] - ENGINE_DECK, 0.0), Visibility::Inherited, RigPart, ChildOf(turntable))).id();
    let sections = std::array::from_fn(|k| part(commands, &a.sections[k], boom, Transform::from_xyz(0.0, 0.07 * k as f32, 0.0)));
    let mut beams = [Entity::PLACEHOLDER; 4];
    let mut jacks = [Entity::PLACEHOLDER; 4];
    for i in 0..4 {
        let (x, side) = (OUTRIGGER_X[i / 2], OUTRIGGER_SIDES[i]);
        let rot = if side > 0.0 { Quat::IDENTITY } else { Quat::from_rotation_y(std::f32::consts::PI) };
        beams[i] = part(commands, &a.beam, body, Transform::from_xyz(x, OUTRIGGER_Y, side * 0.9).with_rotation(rot));
        jacks[i] = part(commands, &a.jack, body, Transform::from_xyz(x, OUTRIGGER_Y, side * 1.0));
    }
    Rig { on: body, turntable, boom, sections, beams, jacks }
}

/// Pose an engine's rig (all in its body's frame): the turntable turned,
/// the boom raised, each fly section slid out past the one below, the
/// outrigger beams out and their jacks down to the ground.
fn pose_rig(rig: &Rig, pose: &LadderPose, parts: &mut Query<&mut Transform, (With<RigPart>, Without<EmergencyTag>)>) {
    if let Ok(mut tf) = parts.get_mut(rig.turntable) {
        tf.rotation = Quat::from_rotation_y(-pose.yaw_rel);
    }
    if let Ok(mut tf) = parts.get_mut(rig.boom) {
        tf.rotation = Quat::from_rotation_z(pose.pitch);
    }
    let off = pose.section_offset();
    for (k, e) in rig.sections.iter().enumerate() {
        if let Ok(mut tf) = parts.get_mut(*e) {
            tf.translation = Vec3::new(off * k as f32, 0.07 * k as f32, 0.0);
        }
    }
    let reach = 0.25 + OUTRIGGER_REACH * pose.outriggers;
    for i in 0..4 {
        let side = OUTRIGGER_SIDES[i];
        if let Ok(mut tf) = parts.get_mut(rig.beams[i]) {
            tf.scale = Vec3::new(1.0, 1.0, reach);
        }
        if let Ok(mut tf) = parts.get_mut(rig.jacks[i]) {
            tf.translation.z = side * (0.9 + reach - 0.12);
            tf.scale = Vec3::new(1.0, 0.12 + (OUTRIGGER_Y - 0.12) * pose.outriggers, 1.0);
        }
    }
}

/// [walk-crossings] Someone lying hurt in the street, waiting for the
/// paramedics (`World::down_on_street`): a pulsing red cross over them, so
/// a casualty is told at a glance from someone asleep on the pavement
/// (Harvey's flag: "is this guy hurt? he should have some indicator").
pub(super) fn hurt_markers(sim: Res<Sim>, time: Res<Time>, tools: Res<crate::tools::ToolState>, mut gizmos: Gizmos) {
    if tools.depth == crate::tools::Depth::Underground {
        return;
    }
    let w = &sim.world;
    let down = w.down_on_street();
    if down.is_empty() {
        return;
    }
    let t = time.elapsed_secs();
    let pulse = 0.6 + 0.4 * (t * 4.0).sin().abs();
    let red = Color::linear_rgb(7.0 * pulse, 0.25, 0.3);
    for &id in &down {
        let Some(c) = w.citizens.get(id) else { continue };
        if c.inside.is_some() || c.activity.is_traveling() {
            continue;
        }
        // Where the figure lies: thrown clear beside the wreck.
        let p = c.pos + SVec2::new(-c.heading.sin(), c.heading.cos()) * 2.6;
        let y = nd_procgen::drawn_ground::surface(w, p) + 2.6 + 0.15 * (t * 2.0).sin();
        let centre = Vec3::new(p.x, y, p.y);
        let (h, v) = (Vec3::X * 0.55, Vec3::Y * 0.55);
        for k in [-0.08f32, 0.0, 0.08] {
            let o = Vec3::Z * k;
            gizmos.line(centre - h + o, centre + h + o, red);
            gizmos.line(centre - v + o, centre + v + o, red);
        }
        gizmos.circle(Isometry3d::new(centre, Quat::IDENTITY), 0.85, red);
        gizmos.line(centre - v * 1.6, Vec3::new(p.x, y - 2.3, p.y), Color::linear_rgb(2.0, 0.1, 0.1));
    }
}
