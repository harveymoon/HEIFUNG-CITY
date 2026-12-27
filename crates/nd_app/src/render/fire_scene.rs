//! [fire-scene] A fire engine's crew at work: firefighters in turnout gear
//! at their places (`crate::fire_scene` says where and doing what), the
//! hose line on the ground, and water arcing from the nozzles onto the
//! fire, with a cloud of spray where it lands (drawn by `flames`). The
//! ladder and outriggers are the engine's own rig (`emergency`).
//! [r45-people] And the crews of police cars and ambulances out on foot. All
//! of them are drawn by `stand_ins`.

use super::stand_ins::{self, Someone};
use super::*;
use crate::fire_scene::{crews_on_foot, engine_scenes, fireboat_scenes, Stream};
use nd_procgen::people::StandIn;
use nd_sim::UnitId;

/// A hose on the ground, and what it was last drawn along.
#[derive(Component)]
pub(super) struct Hose(Vec<Vec3>);

#[derive(Default)]
pub(super) struct SceneEnts {
    figures: Vec<Entity>,
    hoses: Vec<Entity>,
}

#[derive(Default)]
pub(super) struct FireSceneState {
    scenes: HashMap<UnitId, SceneEnts>,
    /// [r45-people] Police and medics out of their units.
    on_foot: Vec<Entity>,
    hose_mat: Option<Handle<StandardMaterial>>,
}

/// Feet on the asphalt as drawn, over the ground under it.
const STEP: f32 = 0.04;

/// A hose lies where its points are, but bends as canvas full of water does:
/// one skin from end to end, on or over the lower of the two points it is
/// between.
fn hose(points: &[Vec3]) -> MeshData {
    const THICK: f32 = 0.045;
    const SIDES: u32 = 8;
    let last = points.len() - 1;
    let mut line: Vec<Vec3> = Vec::new();
    for i in 0..last {
        let [a, b, c, d] = [i.saturating_sub(1), i, i + 1, (i + 2).min(last)].map(|k| points[k]);
        // (A piece a foot long.)
        let pieces = (b.distance(c) / 0.3).ceil().clamp(3.0, 24.0) as usize;
        for t in (0..pieces).map(|k| k as f32 / pieces as f32) {
            let p = 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            line.push(p.with_y(p.y.max(b.y.min(c.y))));
        }
    }
    line.push(points[last]);
    line.dedup_by(|a, b| a.distance(*b) < 0.02);
    let mut m = MeshData::default();
    let (mut across, mut gone) = (Vec3::Y, 0.0);
    for (k, &at) in line.iter().enumerate() {
        let (before, after) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
        let along = (after - before).normalize_or(Vec3::X);
        across = across.reject_from_normalized(along).normalize_or(along.any_orthonormal_vector());
        let over = along.cross(across);
        gone += before.distance(at);
        for s in 0..=SIDES {
            let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            let n = across * a.cos() + over * a.sin();
            m.positions.push((at + n * THICK).to_array());
            m.normals.push(n.to_array());
            m.tangents.push([along.x, along.y, along.z, 1.0]);
            m.uvs.push([gone, a * THICK]);
            m.colors.push([1.0; 4]);
            if k > 0 && s < SIDES {
                let b = (k as u32 - 1) * (SIDES + 1) + s;
                m.indices.extend([b, b + 1, b + SIDES + 1, b + 1, b + SIDES + 2, b + SIDES + 1]);
            }
        }
    }
    m
}

/// Water in the air, and the cloud it breaks up into where it lands on a
/// fire of that intensity.
fn water(stage: &mut flames::Stage, s: &Stream, fire: f32, seed: u32) {
    if s.flow <= 0.0 {
        return;
    }
    stage.jets.push(flames::Jet { from: s.from, to: s.to, arc: s.arc, reach: s.flow, lit: 0.5 * fire });
    if s.flow > 0.4 {
        stage.smoke.push(flames::Smoke { at: s.to - Vec3::Y * 0.4, foot: 1.6, rise: 3.5, wide: 5.0, thick: 0.5 * s.flow, white: 1.0, lit: 0.25 * fire, seed });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_fire_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    game: Res<GameAssets>,
    mut stage: ResMut<flames::Stage>,
    mut st: Local<FireSceneState>,
    mut hoses: Query<(&mut Hose, &mut Mesh3d)>,
    mut crews: Query<(&mut Someone, &mut Transform)>,
) {
    let _t = crate::frame_stats::span("sync_fire_scene");
    let w = &sim.world;
    let drawn = |s: &StandIn, at: Vec3| {
        let who = Someone::from(s);
        (who, who.stand(at, s.yaw))
    };
    let on_foot: Vec<_> = crews_on_foot(w).iter().map(|(_, s)| drawn(s, s.at + Vec3::Y * STEP)).collect();
    stand_ins::keep(&mut commands, &mut st.on_foot, &mut crews, &on_foot, || ());
    let scenes = engine_scenes(w, sim.frac(), &game.rules, &sim.building_tops);
    // [r18-eboats] Fireboats' monitors: the water alone (no crew, no hose).
    for (k, s) in fireboat_scenes(w, sim.frac(), &game.rules, &sim.building_tops).iter().flatten().enumerate() {
        water(&mut stage, s, 1.0, 100 + k as u32);
    }
    st.scenes.retain(|u, s| {
        let stays = !sim.full_rebuild && scenes.iter().any(|x| x.unit == *u);
        if !stays {
            for e in s.figures.drain(..).chain(s.hoses.drain(..)) {
                commands.entity(e).despawn();
            }
        }
        stays
    });
    if scenes.is_empty() {
        return;
    }
    let canvas = st.hose_mat.get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::linear_rgb(0.58, 0.38, 0.09), perceptual_roughness: 0.85, reflectance: 0.3, ..default() })).clone();
    for scene in &scenes {
        let ents = st.scenes.entry(scene.unit).or_default();
        // ── the crew ──
        let crew: Vec<_> = scene
            .figures
            .iter()
            .map(|f| {
                let (who, at) = drawn(&f.who, f.who.at + Vec3::Y * STEP);
                (Someone { hidden: !f.out, walking: f.walking, ..who }, at)
            })
            .collect();
        stand_ins::keep(&mut commands, &mut ents.figures, &mut crews, &crew, || ());
        // ── its hoses, drawn again when they have moved ──
        while ents.hoses.len() > scene.hoses.len() {
            commands.entity(ents.hoses.pop().unwrap()).despawn();
        }
        for (k, line) in scene.hoses.iter().enumerate() {
            let Some(e) = ents.hoses.get(k) else {
                let mesh = meshes.add(to_mesh(&hose(line), false));
                ents.hoses.push(commands.spawn((Mesh3d(mesh), MeshMaterial3d(canvas.clone()), Transform::IDENTITY, Hose(line.clone()))).id());
                continue;
            };
            let Ok((mut was, mut mesh)) = hoses.get_mut(*e) else { continue };
            if was.0.len() != line.len() || was.0.iter().zip(line).any(|(a, b)| a.distance(*b) > 0.01) {
                was.0.clone_from(line);
                mesh.0 = meshes.add(to_mesh(&hose(line), false));
            }
        }
        // ── a tower's burning floors, where the ladder works ──
        if scene.tower && scene.intensity > 0.0 {
            let (out, along) = (scene.facing, SVec2::new(-scene.facing.y, scene.facing.x));
            for k in 0..3u32 {
                let off = k as f32 - 1.0;
                let at = scene.aim + Vec3::new(out.x * 0.35 + along.x * off * 1.5, off * 3.4 - 1.2, out.y * 0.35 + along.y * off * 1.5);
                stage.flames.push(flames::Flames { at, bed: Vec2::new(5.0, 0.4), yaw: -along.y.atan2(along.x), tall: 2.6 + 2.2 * scene.intensity, most: 4.8, force: 0.5 + 0.5 * scene.intensity, seed: scene.incident * 4 + k });
            }
            stage.smoke.push(flames::Smoke { at: scene.aim + Vec3::new(out.x, 1.0, out.y), foot: 5.0, rise: 34.0, wide: 13.0, thick: 0.5 + 0.4 * scene.intensity, white: 0.08, lit: 0.8, seed: scene.incident });
        }
        for (k, s) in scene.streams.iter().enumerate() {
            water(&mut stage, s, scene.intensity, scene.incident * 4 + k as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hose is one skin that faces out, from its first point to its last, and
    /// nowhere under the ground it lies on.
    #[test]
    fn a_hose_lies_on_the_ground_in_one_piece() {
        let points = [Vec3::new(0.0, 0.9, 0.0), Vec3::new(1.0, 0.07, 0.0), Vec3::new(3.0, 0.07, 1.4), Vec3::new(5.0, 0.07, -1.0), Vec3::new(7.0, 1.1, 0.0)];
        let m = hose(&points);
        let at = |i: u32| Vec3::from(m.positions[i as usize]);
        assert!(m.positions.iter().all(|p| p[1] > 0.07 - 0.05), "it dips into the ground");
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| at(t[k]));
            assert!((b - a).cross(c - a).dot(Vec3::from(m.normals[t[0] as usize])) > 0.0, "it faces in at {a}");
        }
        for (ring, end) in [(&m.positions[..8], points[0]), (&m.positions[m.positions.len() - 9..m.positions.len() - 1], points[4])] {
            let middle = ring.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 8.0;
            assert!(middle.distance(end) < 0.01, "{middle} is not {end}");
        }
        let longest = m.positions.chunks(9).map(|r| Vec3::from(r[0])).collect::<Vec<_>>().windows(2).map(|w| w[0].distance(w[1])).fold(0.0, f32::max);
        assert!(longest < 0.5, "a straight piece of {longest} m");
    }
}
