//! [land] Billionaires on the move: black-suited bodyguards on foot around a
//! billionaire walking about, or standing at the curb where the convoy
//! dropped them off. (The convoy's cars are drawn with the other traffic, the
//! police car ahead of it as the police's: `vehicles::car_model`.)

use super::stand_ins::{self, Someone};
use super::*;
use nd_procgen::people::{Duty, StandIn, Stance};

#[derive(Resource, Default)]
pub(super) struct ConvoyRender {
    guards: Vec<Entity>,
}

pub(super) fn sync_convoys(mut commands: Commands, sim: Res<Sim>, mut cr: ResMut<ConvoyRender>, mut guards: Query<(&mut Someone, &mut Transform)>) {
    let _t = crate::frame_stats::span("sync_convoys");
    let w = &sim.world;
    if w.estate.elites.is_empty() && cr.guards.is_empty() {
        return;
    }
    let f = sim.frac();
    // Bodyguards: around a billionaire on foot, or at the curb where the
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
