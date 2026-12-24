//! [land] Billionaires on the move: a flashing red and blue light bar on
//! the police car leading the richest one's convoy (the black escort SUVs
//! and the supercar are ordinary car models), and black-suited bodyguards
//! on foot round a billionaire walking about, or standing at the kerb where
//! the convoy dropped them off.

use super::stand_ins::{self, Someone};
use super::*;
use nd_procgen::people::{Duty, StandIn, Stance};

#[derive(Component)]
pub(super) struct ConvoyTag;

#[derive(Resource, Default)]
pub(super) struct ConvoyRender {
    /// Light bar meshes: red side lit, blue side lit.
    bars: Option<[Handle<Mesh>; 2]>,
    lit: HashMap<CarId, Entity>,
    guards: Vec<Entity>,
}

fn bar_mesh(red_on: bool) -> MeshData {
    let mut m = MeshData::default();
    // [r37-app] (audit 52) The units' lenses: lit, or a tenth when dark.
    let lens = |c: [f32; 3], on: bool| {
        let k = if on { 1.0 } else { 0.1 };
        [c[0] * k, c[1] * k, c[2] * k, 1.0]
    };
    let (r, b) = (lens(super::emergency::LIGHT_RED, red_on), lens(super::emergency::LIGHT_BLUE, !red_on));
    m.boxed(Vec3::new(-0.3, 0.0, -0.45), Vec3::new(0.5, 0.18, 0.8), 0.0, r);
    m.boxed(Vec3::new(-0.3, 0.0, 0.45), Vec3::new(0.5, 0.18, 0.8), 0.0, b);
    m
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_convoys(mut commands: Commands, sim: Res<Sim>, mats: Res<Materials>, mut cr: ResMut<ConvoyRender>, mut meshes: ResMut<Assets<Mesh>>, time: Res<Time>, mut q: Query<(&mut Transform, &mut Mesh3d), With<ConvoyTag>>, mut guards: Query<(&mut Someone, &mut Transform), Without<ConvoyTag>>) {
    let _t = crate::frame_stats::span("sync_convoys");
    let w = &sim.world;
    if w.estate.convoys.is_empty() && w.estate.elites.is_empty() && cr.lit.is_empty() && cr.guards.is_empty() {
        return;
    }
    if cr.bars.is_none() {
        cr.bars = Some([meshes.add(to_mesh(&bar_mesh(true), false)), meshes.add(to_mesh(&bar_mesh(false), false))]);
    }
    let [red, blue] = cr.bars.clone().unwrap();
    let f = sim.frac();
    let t = time.elapsed_secs();
    // Light bars on the police cars leading a convoy.
    let police: Vec<CarId> = w.estate.convoys.iter().filter_map(|c| c.police).filter(|p| w.traffic.cars.contains_key(*p)).collect();
    let stale: Vec<CarId> = cr.lit.keys().copied().filter(|c| !police.contains(c) || sim.full_rebuild).collect();
    for c in stale {
        if let Some(e) = cr.lit.remove(&c) {
            commands.entity(e).despawn();
        }
    }
    for id in police {
        let car = &w.traffic.cars[id];
        let mut pose = car_pose(car, f, w);
        pose.translation.y += 1.55;
        let mesh = if super::emergency::flash_on(t, id) { red.clone() } else { blue.clone() };
        match cr.lit.get(&id).copied() {
            Some(e) => {
                if let Ok((mut tf, mut m)) = q.get_mut(e) {
                    *tf = pose;
                    m.0 = mesh;
                }
            }
            None => {
                let e = commands.spawn((Mesh3d(mesh), MeshMaterial3d(mats.glow()), pose, NotShadowCaster, NotShadowReceiver, ConvoyTag)).id();
                cr.lit.insert(id, e);
            }
        }
    }
    // Bodyguards: round a billionaire on foot, or at the kerb where the
    // convoy left them, for the hour after.
    let tick = w.clock.tick;
    let mut round: Vec<(Someone, Transform)> = Vec::new();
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
            let p = here + SVec2::new(a.cos(), a.sin()) * 1.8;
            // On the way they look where they go, standing they look out.
            let seed = nd_sim::hash::mix2(c.seed, 0x6775_6172 + k as u64);
            let s = StandIn::new(seed, 27 + (seed % 21) as u8, nd_sim::Tier::Mid, Vec3::new(p.x, 0.16, p.y), if walking { heading } else { a }).as_(Duty::Guard, Stance::Up);
            let who = Someone { walking, ..Someone::from(&s) };
            round.push((who, who.stand(s.at, s.yaw)));
        }
    }
    if sim.full_rebuild {
        for e in cr.guards.drain(..) {
            commands.entity(e).despawn();
        }
    }
    stand_ins::keep(&mut commands, &mut cr.guards, &mut guards, &round, || Grounded);
}
