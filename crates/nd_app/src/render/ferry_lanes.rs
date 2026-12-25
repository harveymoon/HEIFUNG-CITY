//! [r18-ferries] The trucks waiting in a large terminal's marshalling
//! lanes for the car ferry to an island. Residents' cars there are drawn
//! as parked cars (`parked.rs`, `ParkKind::Ferry`) and emergency units as
//! units (`emergency.rs`); the trucks are loads, not cars, until they
//! drive off the deck, so they are drawn here at their places
//! (`World::lane_poses`). Rebuilt only when what stands there changes.

use super::*;
use nd_sim::world::car_ferry::LaneVehicle;

#[derive(Resource, Default)]
pub(super) struct FerryLaneRender {
    /// What was drawn: each lorry's place (to a decimetre) and model.
    key: Vec<(i32, i32, i32, u64)>,
    ents: Vec<Entity>,
}

#[derive(Component)]
pub(super) struct FerryLaneTag;

/// What a load for an island drives on, in the lanes and on the deck.
pub(super) fn truck(w: &World, load: &nd_sim::traffic::Cargo) -> nd_sim::VehicleModel {
    let to_site = w.buildings.get(load.to).is_some_and(|b| b.construction.is_some());
    let mut rng = nd_sim::vehicle::model_rng(load.amount.to_bits() as u64, slotmap::Key::data(&load.to).as_ffi());
    nd_sim::VehicleModel::for_cargo(load.resource, None, to_site, true, &mut rng)
}

pub(super) fn sync_ferry_lanes(mut commands: Commands, sim: Res<Sim>, assets: Res<GameAssets>, mut fr: ResMut<FerryLaneRender>, mut vr: ResMut<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let w = &sim.world;
    if w.ports.ferry_freight.is_empty() && fr.ents.is_empty() {
        return;
    }
    let _t = crate::frame_stats::span("sync_ferry_lanes");
    let mut trucks = Vec::new();
    let mut terminals: Vec<nd_sim::BuildingId> = w.ports.ferry_freight.iter().map(|l| l.at).collect();
    terminals.sort();
    terminals.dedup();
    for b in terminals {
        for (v, p, h) in w.lane_poses(b) {
            let LaneVehicle::Lorry(i) = v else { continue };
            let Some(l) = w.ports.ferry_freight.get(i) else { continue };
            trucks.push((p, h, truck(w, &l.cargo)));
        }
    }
    let key: Vec<(i32, i32, i32, u64)> = trucks
        .iter()
        .map(|(p, h, m)| {
            use std::hash::{Hash, Hasher};
            let mut s = std::collections::hash_map::DefaultHasher::new();
            format!("{m:?}").hash(&mut s);
            ((p.x * 10.0) as i32, (p.y * 10.0) as i32, (h * 100.0) as i32, s.finish())
        })
        .collect();
    if key == fr.key && !sim.full_rebuild {
        return;
    }
    // (All are asked for: `all` would stop at the first.)
    if trucks.iter().filter(|l| !vr.ready(&sim, &mut meshes, &l.2, &assets.palette)).count() > 0 {
        return;
    }
    for e in fr.ents.drain(..) {
        commands.entity(e).despawn();
    }
    fr.key = key;
    vr.ensure_materials(&mut materials);
    for (p, h, model) in trucks {
        let v = vr.variant(&mut meshes, &model, &assets.palette);
        let pose = Transform::from_translation(Vec3::new(p.x, 0.05, p.y)).with_rotation(Quat::from_rotation_y(-h));
        let e = v.spawn_body(&mut commands, vr.paint(), (pose, NotShadowCaster, FerryLaneTag, Grounded));
        fr.ents.push(e);
    }
}
