//! [clarity] How a citizen outdoors holds themselves, for the renderer:
//! standing (walking), lying on the ground (hurt in a crash, waiting for
//! the paramedics), or sitting on the kerb (some of the homeless, by their
//! camp or out loitering). Lying down is also how the homeless sleep
//! rough at night.

use super::*;
use crate::services::{IncidentKind, Stage};

/// A figure's pose outdoors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pose {
    Standing,
    /// Flat on the ground.
    Lying,
    /// Sat on the kerb or the pavement.
    SittingKerb,
    /// On a park bench (`Activity::Sitting`).
    Bench,
}

impl World {
    /// Citizens lying hurt on the street until the medics take them:
    /// patients of an open road medical call (a crash, an assault outdoors)
    /// not yet in the ambulance.
    pub fn down_on_street(&self) -> std::collections::HashSet<CitizenId> {
        self.services
            .active()
            .filter(|i| i.kind == IncidentKind::Medical && i.on_road && matches!(i.stage, Stage::Unreported | Stage::Reported | Stage::Dispatched | Stage::OnScene))
            .filter_map(|i| i.citizen)
            .collect()
    }

    /// The pose of one citizen (see `pose_with` to reuse `down_on_street`
    /// across a crowd).
    pub fn pose_of(&self, id: CitizenId) -> Pose {
        self.pose_with(id, &self.down_on_street())
    }

    /// The pose of one citizen, given who is down on the street.
    pub fn pose_with(&self, id: CitizenId, down: &std::collections::HashSet<CitizenId>) -> Pose {
        self.pose_by(id, down, |c| self.is_homeless(c))
    }

    /// [r11-adopt-frames] The pose of one of a crowd, given who is down on
    /// the street and the households sleeping rough
    /// ([`World::homeless_households`]): `pose_with` without a scan of
    /// every homeless household for each idle citizen (a big city's
    /// renderer asks for tens of thousands).
    pub fn pose_among(&self, id: CitizenId, down: &std::collections::HashSet<CitizenId>, homeless: &std::collections::HashSet<HouseholdId>) -> Pose {
        self.pose_by(id, down, |c| self.citizens.get(c).and_then(|c| c.household).is_some_and(|h| homeless.contains(&h)))
    }

    /// [r11-adopt-frames] The households on the street now, for [`World::pose_among`].
    pub fn homeless_households(&self) -> std::collections::HashSet<HouseholdId> {
        self.society.homeless.since.iter().map(|s| s.0).collect()
    }

    fn pose_by(&self, id: CitizenId, down: &std::collections::HashSet<CitizenId>, homeless: impl Fn(CitizenId) -> bool) -> Pose {
        let Some(c) = self.citizens.get(id) else { return Pose::Standing };
        if c.inside.is_some() {
            return Pose::Standing;
        }
        if down.contains(&id) && !c.activity.is_traveling() {
            return Pose::Lying;
        }
        match c.activity {
            Activity::Sitting { .. } => Pose::Bench,
            // [walk-crossings] Never lying or sitting in a street's lanes.
            Activity::Idle if homeless(id) => match homeless_pose(c.seed, self.clock.tick) {
                Pose::Standing => Pose::Standing,
                _ if self.in_carriageway(c.pos) => Pose::Standing,
                p => p,
            },
            _ => Pose::Standing,
        }
    }
}

impl World {
    /// [K17] The ground at `p` in words, for "lying down …" and "sitting
    /// …": on a beach, on a park's grass, else the pavement and its kerb.
    /// A scan of the lots: for one citizen's status line, not a crowd.
    pub fn ground_word(&self, p: Vec2) -> (&'static str, &'static str) {
        match self.lots.values().find(|l| l.contains(p)) {
            Some(l) if l.shore.beach => ("on the beach", "on the sand"),
            // [r19-parkfix] (PF1/PF4) Only on the park's grass, not its
            // paths or car park.
            Some(l) if l.land_use == crate::zoning::LandUse::Park && l.park.as_ref().is_none_or(|k| k.on_grass(p)) => ("on the grass", "on the grass"),
            _ => ("on the pavement", "on the kerb"),
        }
    }
}

/// A homeless person standing around: at night most lie down to sleep;
/// by day some sit on the kerb and a few lie down, changing every hour or
/// so (from the seed, so it does not flicker frame to frame).
pub fn homeless_pose(seed: u64, tick: u64) -> Pose {
    let hour = (tick / 60) % 24;
    let night = hour >= crate::homeless::NIGHT_HOUR || hour < crate::homeless::WAKE_HOUR;
    let slot = tick / 70;
    let roll = crate::hash::quick(seed, slot) >> 58; // 0..64
    match (night, roll) {
        (true, 0..=47) => Pose::Lying,
        (true, _) => Pose::SittingKerb,
        (false, 0..=7) => Pose::Lying,
        (false, 8..=27) => Pose::SittingKerb,
        _ => Pose::Standing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homeless_people_sometimes_lie_down_or_sit_on_the_kerb() {
        let poses: Vec<Pose> = (0..400u64).map(|s| homeless_pose(s.wrapping_mul(0x2545_F491_4F6C_DD1D), 12 * 60)).collect();
        let n = |p: Pose| poses.iter().filter(|&&q| q == p).count();
        assert!(n(Pose::Lying) > 10 && n(Pose::SittingKerb) > 60 && n(Pose::Standing) > 150, "by day: {} lying, {} sitting, {} standing", n(Pose::Lying), n(Pose::SittingKerb), n(Pose::Standing));
        let night: Vec<Pose> = (0..400u64).map(|s| homeless_pose(s.wrapping_mul(0x2545_F491_4F6C_DD1D), 2 * 60)).collect();
        assert!(night.iter().all(|&p| p != Pose::Standing), "nobody stands about at night");
        assert!(night.iter().filter(|&&p| p == Pose::Lying).count() > 250, "most sleep");
    }

    /// [K17] Someone lying on a beach is not "on the pavement".
    #[test]
    fn the_status_names_the_ground_they_lie_on() {
        let mut w = World::new(WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        w.implement();
        let lot = w.lots.iter().find(|(_, l)| l.usable() && l.area() > 200.0).map(|(id, _)| id).expect("a lot");
        let at = w.lots[lot].center;
        assert_eq!(w.ground_word(Vec2::new(1.0e5, 1.0e5)).0, "on the pavement");
        w.lots[lot].shore.beach = true;
        assert_eq!(w.ground_word(at), ("on the beach", "on the sand"));
        w.lots[lot].shore.beach = false;
        w.lots[lot].land_use = crate::zoning::LandUse::Park;
        assert_eq!(w.ground_word(at).0, "on the grass");
        // [r19-parkfix] (PF1/PF4) A park's path and car park are pavement.
        let mut k = crate::park::ParkLayout::bare(crate::buildings::Tier::Mid, Vec::new(), 100.0);
        k.paths.push(vec![at + Vec2::new(-5.0, 0.0), at + Vec2::new(5.0, 0.0)]);
        k.car_park = Some(crate::park::ParkCarPark { outline: [at + Vec2::new(20.0, 20.0), at + Vec2::new(30.0, 20.0), at + Vec2::new(30.0, 30.0), at + Vec2::new(20.0, 30.0)], spaces: Vec::new(), entry: at, own: true });
        w.lots[lot].park = Some(k);
        let lawn = at + Vec2::new(0.0, 6.0);
        let yard = at + Vec2::new(25.0, 25.0);
        assert!(w.lots[lot].contains(lawn), "the test's lawn spot is in the lot");
        assert_eq!(w.ground_word(at).0, "on the pavement", "on the park's path");
        assert_eq!(w.ground_word(lawn).0, "on the grass", "off the path");
        if w.lots[lot].contains(yard) {
            assert_eq!(w.ground_word(yard).0, "on the pavement", "in the park's car park");
        }
        assert!(!w.lots[lot].park.as_ref().unwrap().on_grass(yard), "the car park is not grass");
    }
}

#[cfg(test)]
mod pose_among_tests {
    use super::*;

    /// [r11-adopt-frames] A crowd's poses with the homeless gathered once
    /// are the poses one by one.
    #[test]
    fn poses_among_a_crowd_are_the_poses_one_by_one() {
        let mut w = World::new(crate::WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        let mut minds = crate::mind::IdleMind;
        // Until people have moved in.
        for _ in 0..30_000 {
            if w.citizens.len() >= 20 {
                break;
            }
            w.tick(&mut minds);
        }
        // Half the households on the street, everyone standing about.
        let hs: Vec<HouseholdId> = w.households.keys().collect();
        for (i, h) in hs.iter().enumerate() {
            if i % 2 == 0 {
                w.society.homeless.since.push((*h, 0));
            }
        }
        let ids: Vec<CitizenId> = w.citizens.keys().collect();
        assert!(!ids.is_empty());
        for id in &ids {
            let c = w.citizens.get_mut(*id).unwrap();
            c.inside = None;
            c.activity = Activity::Idle;
        }
        let down = w.down_on_street();
        let homeless = w.homeless_households();
        let mut lying_or_sitting = 0;
        for tick in [w.clock.tick, w.clock.tick + 60 * 13] {
            w.clock.tick = tick;
            for id in &ids {
                let p = w.pose_with(*id, &down);
                assert_eq!(w.pose_among(*id, &down, &homeless), p);
                lying_or_sitting += (p != Pose::Standing) as u32;
            }
        }
        assert!(lying_or_sitting > 0, "some of the homeless sit or lie");
    }
}
