//! [land] Billionaires on the move: black-suited bodyguards on foot around a
//! billionaire walking about, or standing at the curb where the convoy
//! dropped them off. (The convoy's cars are drawn with the other traffic, the
//! police car ahead of it as the police's: `vehicles::car_model`.)

use super::*;

#[derive(Component)]
pub(super) struct ConvoyTag;

#[derive(Resource, Default)]
pub(super) struct ConvoyRender {
    guard: Option<Handle<Mesh>>,
    guards: Vec<Entity>,
}

/// A bodyguard: black suit, white shirt at the collar, dark glasses.
fn guard_mesh() -> MeshData {
    let mut m = MeshData::default();
    let suit = [0.02, 0.02, 0.025, 1.0];
    m.boxed(Vec3::new(-0.11, 0.45, 0.0), Vec3::new(0.16, 0.9, 0.18), 0.0, suit);
    m.boxed(Vec3::new(0.11, 0.45, 0.0), Vec3::new(0.16, 0.9, 0.18), 0.0, suit);
    m.boxed(Vec3::new(0.0, 1.25, 0.0), Vec3::new(0.5, 0.7, 0.28), 0.0, suit);
    m.boxed(Vec3::new(0.0, 1.55, 0.13), Vec3::new(0.14, 0.12, 0.04), 0.0, [0.9, 0.9, 0.9, 1.0]);
    m.boxed(Vec3::new(-0.3, 1.2, 0.0), Vec3::new(0.11, 0.62, 0.14), 0.0, suit);
    m.boxed(Vec3::new(0.3, 1.2, 0.0), Vec3::new(0.11, 0.62, 0.14), 0.0, suit);
    m.boxed(Vec3::new(0.0, 1.78, 0.0), Vec3::new(0.22, 0.26, 0.24), 0.0, [0.42, 0.30, 0.22, 1.0]);
    m.boxed(Vec3::new(0.0, 1.8, 0.12), Vec3::new(0.2, 0.05, 0.03), 0.0, [0.01, 0.01, 0.01, 1.0]);
    m
}

pub(super) fn sync_convoys(mut commands: Commands, sim: Res<Sim>, mats: Res<Materials>, mut cr: ResMut<ConvoyRender>, mut meshes: ResMut<Assets<Mesh>>) {
    let _t = crate::frame_stats::span("sync_convoys");
    let w = &sim.world;
    if w.estate.elites.is_empty() && cr.guards.is_empty() {
        return;
    }
    let guard_mesh = cr.guard.get_or_insert_with(|| meshes.add(to_mesh(&guard_mesh(), false))).clone();
    let f = sim.frac();
    // Bodyguards: around a billionaire on foot, or at the curb where the
    // convoy left them, for the hour after.
    let tick = w.clock.tick;
    let mut spots: Vec<(SVec2, f32)> = Vec::new();
    for e in &w.estate.elites {
        let Some(c) = w.citizens.get(e.citizen) else { continue };
        let walking = matches!(c.activity, nd_sim::Activity::Traveling { .. });
        let stop = w.estate.convoys.iter().find(|v| v.citizen == e.citizen).and_then(|v| v.stop).filter(|(_, until)| *until > tick).map(|(p, _)| p);
        let (here, heading) = if walking {
            (if c.prev_pos.distance(c.pos) < 30.0 { c.prev_pos.lerp(c.pos, f) } else { c.pos }, c.heading)
        } else if let Some(p) = stop {
            (p, c.heading)
        } else {
            continue;
        };
        let n = e.guards().max(2) as usize;
        for k in 0..n {
            let a = heading + std::f32::consts::FRAC_PI_4 + k as f32 / n as f32 * std::f32::consts::TAU;
            spots.push((here + SVec2::new(a.cos(), a.sin()) * 1.8, heading));
        }
    }
    if sim.full_rebuild {
        for e in cr.guards.drain(..) {
            commands.entity(e).despawn();
        }
    }
    while cr.guards.len() < spots.len() {
        let e = commands.spawn((Mesh3d(guard_mesh.clone()), MeshMaterial3d(mats.glow()), Transform::from_xyz(0.0, -100.0, 0.0), Visibility::Hidden, ConvoyTag, Grounded)).id();
        cr.guards.push(e);
    }
    for (k, e) in cr.guards.iter().enumerate() {
        match spots.get(k) {
            Some((p, heading)) => {
                let tf = Transform::from_translation(Vec3::new(p.x, 0.0, p.y)).with_rotation(Quat::from_rotation_y(-heading + std::f32::consts::FRAC_PI_2));
                commands.entity(*e).insert((tf, Visibility::Inherited));
            }
            None => {
                commands.entity(*e).insert(Visibility::Hidden);
            }
        }
    }
}
