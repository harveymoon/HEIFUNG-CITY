//! [r18-detail] The cars parked on lots and parking decks.
//!
//! A style parks its cars with `nd_procgen::vehicles::draw_parked`; in the
//! city (`Extras::live_parked`) they are not drawn into the building's mesh
//! but left in `Geometry::parked`, and each stands here as a vehicle of its
//! own like the cars at the kerb: the far model beyond the near range and
//! the near model (wheels in place) within it, the two cross-faded. They are
//! part of their chunk (spawned with its meshes, gone when it is redrawn).

use super::vehicles::{CarFar, VehicleRender};
use super::*;

/// A car standing on a lot or a deck, dressed in its model by
/// [`dress_lot_cars`].
#[derive(Component)]
pub(crate) struct LotCar(pub nd_sim::VehicleModel);

/// The entity of a parked car, at its place, to be dressed.
pub(super) fn spawn_lot_car(commands: &mut Commands, c: &nd_procgen::ParkedCar) -> Entity {
    let tf = Transform::from_translation(c.at).with_rotation(Quat::from_rotation_y(-c.yaw));
    commands.spawn((tf, Visibility::default(), LotCar(c.model))).id()
}

/// Give the new lot cars their far body and near model.
pub(super) fn dress_lot_cars(mut commands: Commands, sim: Res<Sim>, assets: Res<GameAssets>, mut vr: ResMut<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, fresh: Query<(Entity, &LotCar), Without<CarFar>>) {
    if fresh.is_empty() {
        return;
    }
    let _t = crate::frame_stats::span("dress_lot_cars");
    vr.ensure_materials(&mut materials);
    let paint = vr.paint();
    for (e, car) in &fresh {
        if !vr.ready(&sim, &mut meshes, &car.0, &assets.palette) {
            continue;
        }
        let v = vr.variant(&mut meshes, &car.0, &assets.palette);
        v.dress_body(&mut commands, e, paint.clone());
    }
}
