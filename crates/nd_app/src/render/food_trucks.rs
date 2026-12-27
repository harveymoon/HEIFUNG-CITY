//! [r14-foodtrucks] Food trucks standing at the curb (`world.food_trucks`):
//! the van or cart itself (the vehicle mesh in its type's livery, its hatch
//! up over a lit kitchen while it is open for business), and then what it
//! puts out on the sidewalk: an A-board menu, stools and a high table. The
//! lights take the shared glow material, so a truck trading after dark glows.
//! Trucks on the road are cars of the traffic model and drawn with them;
//! at home they are out of sight in the yard.

use super::*;

#[derive(Component, Clone, Copy)]
pub(super) struct FoodTruckTag;

#[derive(Resource, Default)]
pub(super) struct FoodTruckRender {
    /// Tick and truck count drawn for.
    key: Option<(u64, usize)>,
    /// Each drawn truck: where (decimetres), open, and its entities.
    trucks: HashMap<nd_sim::food_trucks::TruckId, ((i32, i32), bool, Vec<Entity>)>,
    /// The open stall's meshes per type: body, lights.
    stalls: HashMap<u8, (Handle<Mesh>, Handle<Mesh>)>,
}

/// [r45-people] Where a van's cook stands: on the sidewalk at the front end of
/// its counter (`food_stall`: 0.6 m ahead of its middle, 1.5 m out).
pub(super) fn cook_spot(p: &nd_sim::food_trucks::Pitch) -> SVec2 {
    p.pos + p.fwd() * 1.05 + p.out() * 1.50
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_food_trucks(mut commands: Commands, sim: Res<Sim>, assets: Res<GameAssets>, mats: Res<Materials>, mut fr: ResMut<FoodTruckRender>, mut vr: ResMut<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let _t = crate::frame_stats::span("sync_food_trucks");
    let w = &sim.world;
    let key = (w.clock.tick, w.food_trucks.trucks.len());
    if fr.key == Some(key) && !sim.full_rebuild {
        return;
    }
    fr.key = Some(key);
    vr.ensure_materials(&mut materials);
    let mut seen: std::collections::HashSet<nd_sim::food_trucks::TruckId> = std::collections::HashSet::new();
    for (id, p, heading, model, open, kind) in w.parked_food_trucks() {
        seen.insert(id);
        let at = ((p.x * 10.0) as i32, (p.y * 10.0) as i32);
        if fr.trucks.get(&id).is_some_and(|(k, o, _)| *k == at && *o == open) && !sim.full_rebuild {
            continue;
        }
        let model = nd_sim::VehicleModel { boxed: open as u8, ..model };
        if !vr.ready(&sim, &mut meshes, &model, &assets.palette) {
            fr.key = None;
            continue;
        }
        if let Some((_, _, es)) = fr.trucks.remove(&id) {
            for e in es {
                commands.entity(e).despawn();
            }
        }
        let v = vr.variant(&mut meshes, &model, &assets.palette);
        let finish = vr.finish_of(model.class);
        let pose = Transform::from_translation(Vec3::new(p.x, 0.05, p.y)).with_rotation(Quat::from_rotation_y(-heading));
        let on = (FoodTruckTag, Grounded, super::lift::AtCurb(w.food_trucks.trucks.get(id).and_then(|t| t.place.pitch()).map(|p| p.segment)));
        let mut es = vec![
            v.spawn_body(&mut commands, vr.paint(), (pose, NotShadowCaster, on)),
            v.spawn_lights(&mut commands, mats.glow(), (pose, NotShadowCaster, NotShadowReceiver, on)),
        ];
        if open {
            let k = kind as u8;
            let (body, lights) = fr
                .stalls
                .entry(k)
                .or_insert_with(|| {
                    let (b, l) = nd_procgen::vehicles::food_stall(k);
                    (meshes.add(to_mesh(&b, true)), meshes.add(to_mesh(&l, false)))
                })
                .clone();
            es.push(commands.spawn((Mesh3d(body), MeshMaterial3d(finish), pose, NotShadowCaster, on)).id());
            es.push(commands.spawn((Mesh3d(lights), MeshMaterial3d(mats.glow()), pose, NotShadowCaster, NotShadowReceiver, on)).id());
        }
        fr.trucks.insert(id, (at, open, es));
    }
    let gone: Vec<nd_sim::food_trucks::TruckId> = fr.trucks.keys().copied().filter(|id| !seen.contains(id)).collect();
    for id in gone {
        if let Some((_, _, es)) = fr.trucks.remove(&id) {
            for e in es {
                commands.entity(e).despawn();
            }
        }
    }
}
