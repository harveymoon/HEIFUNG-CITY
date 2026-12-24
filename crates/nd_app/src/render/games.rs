//! [games] Stadium game days drawn: the crowd in the stands while the
//! gates are open and the game is on, the two teams on a floodlit pitch
//! during the game, fans milling at the gates coming and going, and the
//! away fans' cars parked in rows on the plaza (`World::game_phase`,
//! `World::game_cars_parked`). The dressing comes with the stadium's
//! geometry (`nd_procgen::GameRig`): the pitch's is spawned hidden with its
//! chunk; [r45-people] the people come as the gates open, a few hundred a
//! frame, and go when they leave (`stand_ins`).

use super::stand_ins::{self, Someone};
use super::*;
use nd_procgen::people::StandIn;
use nd_sim::world::games::GamePhase;

/// Which part of a stadium's game-day dressing something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GamePart {
    Stands,
    Pitch,
    Outside,
}

/// The pitch under its lights, its lamps and their light, the ball.
#[derive(Component)]
pub(super) struct GameDress {
    pub(super) building: BuildingId,
}

/// What a stadium's game brings that is spawned when it is on: an entity with
/// no mesh, kept with the stadium's chunk, whose children the people are.
#[derive(Component)]
pub(super) struct GameDay {
    pub(super) building: BuildingId,
    /// The bays its away fans park in.
    pub(super) slots: Vec<(Vec3, f32)>,
    /// The people by part, and those of them who are there.
    people: [(GamePart, Vec<StandIn>, Vec<Entity>); 3],
}

/// One of the two teams on the pitch, about a place of their own.
#[derive(Component)]
pub(super) struct Player(StandIn);

/// A full bowl is a crowd from a long way off.
const STANDS_REACH: f32 = 1500.0;
/// The floodlights: lumens per square meter of their range, so that the crowd
/// is as well lit as the sidewalk under a street lamp.
const FLOOD_LUMENS: f32 = 2.4e4;
/// People who come and go in a frame at most.
const COME_PER_FRAME: usize = 250;

/// Spawn a stadium's game-day dressing, hidden, and what comes with a game.
pub(super) fn spawn_game_rig(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, rig: &nd_procgen::GameRig) -> Vec<Entity> {
    let Some(building) = rig.building else { return Vec::new() };
    let mut out = Vec::new();
    for (s, m) in rig.pitch.iter() {
        let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(m, !s.is_glow()))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, GameDress { building }, BuildingTag));
        if s.is_glow() {
            e.insert(NotShadowReceiver);
        }
        out.push(e.id());
    }
    if let Some((at, high, rim)) = rig.light {
        let light = SpotLight { color: Color::linear_rgb(1.0, 0.98, 0.93), intensity: 0.0, range: high * 1.35, radius: 0.5, shadow_maps_enabled: false, inner_angle: rim * 0.8, outer_angle: rim * 1.05, ..default() };
        out.push(commands.spawn((light, Transform::from_translation(at).looking_to(Vec3::NEG_Y, Vec3::X), Visibility::Hidden, GameDress { building }, BuildingTag)).id());
    }
    let people = [(GamePart::Stands, rig.stands.clone(), Vec::new()), (GamePart::Pitch, rig.players.clone(), Vec::new()), (GamePart::Outside, rig.outside.clone(), Vec::new())];
    out.push(commands.spawn((Transform::IDENTITY, Visibility::Inherited, GameDay { building, slots: rig.slots.clone(), people }, BuildingTag)).id());
    out
}

/// Where a player is `secs` into the game, and the way they go: back and forth
/// about their place at a jog or a walk.
fn player_at(p: &StandIn, secs: f64) -> (Vec3, SVec2) {
    let part = |k: u32| ((p.seed >> (k * 10)) % 1000) as f64 / 1000.0;
    let (wide, long) = (4.0 + 4.0 * part(0), 5.0 + 5.0 * part(1));
    // (The two never add up to more than a jog.)
    let (a, b) = (1.1 / wide * (0.7 + 0.6 * part(2)), 1.1 / long * (0.7 + 0.6 * part(3)));
    let (sa, ca) = (secs * a + part(4) * 6.283).sin_cos();
    let (sb, cb) = (secs * b + part(5) * 6.283).sin_cos();
    (p.at + Vec3::new((wide * sa) as f32, 0.0, (long * sb) as f32), SVec2::new((wide * a * ca) as f32, (long * b * cb) as f32))
}

/// Is `part` shown in `phase`?
pub(super) fn shown(part: GamePart, phase: Option<GamePhase>) -> bool {
    match (part, phase) {
        (_, None) => false,
        (GamePart::Stands, Some(p)) => p != GamePhase::Leaving,
        (GamePart::Pitch, Some(p)) => p == GamePhase::Live,
        (GamePart::Outside, Some(p)) => p != GamePhase::Live,
    }
}

/// Bays drawn per step of the parked count (the cars mesh is rebuilt when
/// it crosses one).
const BAY_STEP: u32 = 4;

/// Show the dressing by each stadium's game phase, and park the away
/// fans' cars in its bays.
#[allow(clippy::type_complexity)]
pub(super) fn sync_game_days(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    mats: Res<Materials>,
    look: Res<sky::SkyLook>,
    lighting: Res<Lighting>,
    mut dress: Query<(&GameDress, &mut Visibility, Option<&mut SpotLight>)>,
    mut days: Query<(Entity, &mut GameDay)>,
    mut players: Query<(&Player, &mut Someone, &mut Transform)>,
    mut cars: Local<HashMap<BuildingId, (u32, Entity)>>,
) {
    let _t = crate::frame_stats::span("sync_game_days");
    let w = &sim.world;
    if sim.full_rebuild {
        for (_, (_, e)) in cars.drain() {
            commands.entity(e).despawn();
        }
    }
    let night = if lighting.heat { 0.0 } else { street_look::lamp_night(look.daylight) };
    for (d, mut v, light) in dress.iter_mut() {
        let want = if shown(GamePart::Pitch, w.game_phase(d.building)) { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
        if let Some(mut l) = light {
            let k = FLOOD_LUMENS * l.range * l.range * night;
            if (l.intensity - k).abs() > k * 0.01 + 1.0 {
                l.intensity = k;
            }
        }
    }
    let mut left = COME_PER_FRAME;
    for (day, mut d) in days.iter_mut() {
        let phase = w.game_phase(d.building);
        // (Not written, or seen as changed, unless someone comes or goes.)
        if d.people.iter().all(|(part, all, there)| if shown(*part, phase) { there.len() == all.len() } else { there.is_empty() }) {
            continue;
        }
        for (part, all, there) in &mut d.people {
            while left > 0 && !shown(*part, phase) {
                let Some(e) = there.pop() else { break };
                commands.entity(e).despawn();
                left -= 1;
            }
            while left > 0 && shown(*part, phase) && there.len() < all.len() {
                let s = &all[there.len()];
                let mut e = commands.spawn((stand_ins::standing(s), ChildOf(day)));
                match part {
                    GamePart::Stands => {
                        e.insert(Someone { reach: STANDS_REACH, ..Someone::from(s) });
                    }
                    GamePart::Pitch => {
                        e.insert(Player(*s));
                    }
                    GamePart::Outside => {}
                }
                there.push(e.id());
                left -= 1;
            }
        }
    }
    let secs = (w.clock.tick as f64 + f64::from(sim.frac())) * f64::from(w.config.traffic_seconds_per_tick);
    for (p, mut who, mut at) in &mut players {
        let (now, going) = player_at(&p.0, secs);
        *at = who.stand(now, going.y.atan2(going.x));
        who.set_if_neq(Someone { walking: true, ..*who });
    }
    let mut seen = HashSet::new();
    for (_, b) in days.iter() {
        seen.insert(b.building);
        let n = (w.game_cars_parked(b.building).div_ceil(BAY_STEP) * BAY_STEP).min(b.slots.len() as u32);
        let have = cars.get(&b.building).map(|c| c.0);
        if have == Some(n) {
            continue;
        }
        if let Some((_, e)) = cars.remove(&b.building) {
            commands.entity(e).despawn();
        }
        if n == 0 {
            continue;
        }
        let mut m = MeshData::default();
        for (k, (p, yaw)) in b.slots.iter().take(n as usize).enumerate() {
            let paint = CAR_PAINT[(nd_sim::hash::mix(k as u64, 0xCA75) % CAR_PAINT.len() as u64) as usize];
            m.boxed(*p + Vec3::Y * 0.55, Vec3::new(4.2, 0.8, 1.8), *yaw, paint);
            m.boxed(*p + Vec3::Y * 1.2, Vec3::new(2.2, 0.55, 1.6), *yaw, [0.12, 0.14, 0.17, 1.0]);
        }
        let e = commands.spawn((Mesh3d(meshes.add(shared_mesh(&m, true))), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, BuildingTag)).id();
        cars.insert(b.building, (n, e));
    }
    let gone: Vec<BuildingId> = cars.keys().copied().filter(|b| !seen.contains(b)).collect();
    for b in gone {
        if let Some((_, e)) = cars.remove(&b) {
            commands.entity(e).despawn();
        }
    }
}

const CAR_PAINT: [[f32; 4]; 7] = [[0.7, 0.1, 0.1, 1.0], [0.1, 0.2, 0.55, 1.0], [0.8, 0.8, 0.82, 1.0], [0.08, 0.08, 0.09, 1.0], [0.45, 0.47, 0.5, 1.0], [0.85, 0.6, 0.1, 1.0], [0.15, 0.4, 0.25, 1.0]];

#[cfg(test)]
mod tests {
    use super::*;

    /// G18: the stands fill from the gates opening, the teams are out only
    /// for the game, the crowd mills outside coming and going.
    #[test]
    fn the_dressing_follows_the_game() {
        use GamePart::*;
        use GamePhase::*;
        assert!(!shown(Stands, None) && !shown(Pitch, None) && !shown(Outside, None));
        assert!(shown(Stands, Some(Gates)) && !shown(Pitch, Some(Gates)) && shown(Outside, Some(Gates)));
        assert!(shown(Stands, Some(Live)) && shown(Pitch, Some(Live)) && !shown(Outside, Some(Live)));
        assert!(!shown(Stands, Some(Leaving)) && !shown(Pitch, Some(Leaving)) && shown(Outside, Some(Leaving)));
    }
}
