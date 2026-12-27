//! [r45-cars] Vehicles set down on the map for a picture (the remote
//! `vehicle_show`): one of any variant, or a line of them side by side, with
//! people in the seats if asked for. They are drawn like parked ones and
//! nothing else: the sim knows nothing of them and they are never saved.

use super::close_cars::Aboard;
use super::lift::Grounded;
use super::switch_lamps::LampOf;
use super::vehicles::VehicleRender;
use super::*;

/// What is asked to stand where.
#[derive(Resource, Default)]
pub(crate) struct VehicleShow {
    pub(crate) cars: Vec<ShownCar>,
    /// Counted up with every change of `cars`.
    pub(crate) version: u32,
    drawn: (u32, Vec<Entity>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShownCar {
    pub(crate) model: nd_sim::VehicleModel,
    pub(crate) at: SVec2,
    pub(crate) heading: f32,
    /// People in its seats, from the driver's on.
    pub(crate) people: u8,
}

pub(super) fn sync_vehicle_show(mut commands: Commands, assets: Res<GameAssets>, mats: Res<Materials>, mut show: ResMut<VehicleShow>, mut vr: ResMut<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>) {
    if show.drawn.0 == show.version {
        return;
    }
    show.drawn.0 = show.version;
    for e in std::mem::take(&mut show.drawn.1) {
        commands.entity(e).try_despawn();
    }
    let mut out = Vec::new();
    for (i, c) in show.cars.iter().enumerate() {
        let v = vr.variant(&mut meshes, &c.model, &assets.palette);
        let pose = Transform::from_translation(Vec3::new(c.at.x, 0.05, c.at.y)).with_rotation(Quat::from_rotation_y(-c.heading));
        let body = v.spawn_body(&mut commands, vr.paint(), (pose, NotShadowCaster, Aboard::Plain { people: c.people, seed: i as u64 }, Grounded));
        v.spawn_lamps(&mut commands, mats.glow(), body, LampOf::Shown);
        out.push(body);
        out.push(v.spawn_lights(&mut commands, mats.glow(), (pose, NotShadowCaster, NotShadowReceiver, Grounded)));
    }
    show.drawn.1 = out;
}
