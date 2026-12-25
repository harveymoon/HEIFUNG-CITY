//! [social] Who meets whom: encounters on the street and in places, and
//! whether they get talking.

use super::*;

/// [r45-crowd] People who set off together stand this near each other, and
/// those further apart than this on the way go on by themselves, meters.
const SAME_DOOR: f32 = 3.0;
const LOST_SIGHT: f32 = 30.0;

impl World {
    /// The citizen's people (empty when they know nobody).
    pub fn circle_of(&self, cid: CitizenId) -> Option<&Circle> {
        self.social.circles.get(&cid)
    }

    /// Pace for a walker at `start` heading `dir`: the slowest's of those they
    /// walk with. [r45-crowd] And slower still for whoever has got ahead, until
    /// they are side by side again.
    pub(in crate::world) fn social_pace(&self, id: CitizenId, pace: f32, start: Vec2, dir: Vec2) -> f32 {
        let with = |who: CitizenId| {
            let (f, _) = self.social.walking_with.get(&who)?;
            let c = self.citizens.get(*f).filter(|c| matches!(c.activity, Activity::Traveling { .. }) && c.mode == TravelMode::Walk)?;
            Some((*f, c, self.peds.walkers.get(f)?.pace))
        };
        let Some((f, c, theirs)) = with(id) else { return pace };
        // (A family goes with the one whose idea it was, who goes with the
        // last of them: all of them know the slowest of these.)
        let slowest = with(f).map_or(theirs, |x| x.2.min(theirs)).min(pace);
        // Where the friend was as the tick began: those with a lower id have
        // walked already.
        let there = if f < id { c.prev_pos } else { c.pos } - start;
        let ahead = -there.dot(dir);
        if ahead > 1.0 && there.length() < LOST_SIGHT { slowest * 0.6 } else { slowest }
    }

    /// [r45-crowd] `mate` has set off with `lead` for the same place from the
    /// same door. Both on foot, they go the same way, side by side
    /// (`Social::walking_with`).
    pub(in crate::world) fn walk_together(&mut self, lead: CitizenId, mate: CitizenId) {
        let on_foot = |id: CitizenId| {
            let c = self.citizens.get(id).filter(|c| c.mode == TravelMode::Walk)?;
            match &c.activity {
                Activity::Traveling { path, idx: 0, .. } => Some((c.pos, path)),
                _ => None,
            }
        };
        let (Some((p, way)), Some((q, other))) = (on_foot(lead), on_foot(mate)) else { return };
        if p.distance(q) > SAME_DOOR || way.last() != other.last() {
            return;
        }
        let way = way.clone();
        let len = p.distance(way[0]) + way.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        let until = self.clock.tick + 20 + (2.0 * len / self.config.walk_speed.max(0.1)) as u64;
        if let Activity::Traveling { path, .. } = &mut self.citizens[mate].activity {
            *path = way;
        }
        self.social.walking_with.insert(mate, (lead, until));
        self.social.walking_with.insert(lead, (mate, until));
    }

    /// [r45-crowd] The place of `id` side by side with those who set off with
    /// them, to the right of the middle, and half the width they all take
    /// (`Walker::abreast`). And the one whose line of the way they all keep to
    /// (each on their own, two friends walked up to two meters apart).
    pub(in crate::world) fn place_abreast(&self, id: CitizenId) -> (CitizenId, (f32, f32)) {
        let with = &self.social.walking_with;
        let Some((f, _)) = with.get(&id) else { return (id, (0.0, 0.0)) };
        // The one the others go with (of two, whichever comes first).
        let goes_with = |who: CitizenId| with.iter().filter(move |(_, (l, _))| *l == who).count();
        let lead = if goes_with(id) > 1 || (goes_with(*f) <= 1 && id < *f) { id } else { *f };
        let all: Vec<CitizenId> = std::iter::once(lead).chain(with.iter().filter(|(who, (l, _))| *l == lead && **who != lead).map(|(who, _)| *who)).collect();
        let half = (all.len() - 1) as f32 * crate::pedestrians::TOGETHER * 0.5;
        let place = all.iter().position(|x| *x == id).unwrap_or(0) as f32 * crate::pedestrians::TOGETHER - half;
        (lead, (place, half))
    }

    pub(in crate::world) fn encounters(&mut self) {
        let tick = self.clock.tick;
        // Homes with a guest in: only there do the people at home count
        // (neighbours at home in a block rarely meet, and most people are
        // at home, so leaving them out keeps the round cheap).
        let mut guests: Vec<u64> = self
            .citizens
            .values()
            .filter_map(|c| match c.activity {
                Activity::Visiting(b) if self.buildings.get(b).is_some_and(|x| x.land_use == LandUse::Residential) => Some(key64(b)),
                _ => None,
            })
            .collect();
        guests.sort_unstable();
        guests.dedup();
        let mut spots: Vec<(u8, u64, CitizenId)> = Vec::with_capacity(self.citizens.len() / 2);
        for (id, c) in self.citizens.iter() {
            if !c.out_alone() || c.asleep {
                continue;
            }
            let s = match &c.activity {
                Activity::Visiting(b) => {
                    let Some(bld) = self.buildings.get(*b) else { continue };
                    let setting = match bld.service {
                        Some(s) if s.kind == ServiceKind::Stadium => Setting::Stadium,
                        Some(_) => Setting::Street,
                        None if bld.is_parking() => Setting::Street,
                        None if bld.land_use == LandUse::Residential => Setting::Home,
                        None if bld.land_use == LandUse::Park => Setting::Park,
                        None => Setting::Venue,
                    };
                    (setting, key64(*b))
                }
                Activity::AtHome => match c.inside.map(key64) {
                    Some(k) if guests.binary_search(&k).is_ok() => (Setting::Home, k),
                    _ => continue,
                },
                Activity::Sitting { at, park } => match self.seats.taken.get(&benches::seat_key(*at)) {
                    Some(s) if s.who == id => (Setting::Bench, ((s.bench.0 as u32 as u64) << 32) | s.bench.1 as u32 as u64),
                    _ => (Setting::Park, key64(*park)),
                },
                Activity::Working => match c.inside {
                    Some(b) => (Setting::Work, key64(b)),
                    None => continue,
                },
                Activity::Riding { bus } => (Setting::Transit, key64(*bus)),
                Activity::OnTrain { train } => (Setting::Transit, key64(*train) ^ (1 << 62)),
                Activity::OnMetro { train } => (Setting::Transit, key64(*train) ^ (2 << 62)),
                // [cable] The same cabin, high over the town.
                Activity::OnCable { line, cabin } => (Setting::Transit, key64(*line) ^ ((*cabin as u64) << 40) ^ (3 << 62)),
                Activity::Waiting { at } => (Setting::Stop, cell(*at, 8.0)),
                Activity::Traveling { .. } if c.mode == TravelMode::Walk => (Setting::Street, cell(c.pos, STREET_CELL)),
                Activity::Idle => (Setting::Street, cell(c.pos, STREET_CELL)),
                _ => continue,
            };
            spots.push((setting_code(s.0), s.1, id));
        }
        spots.sort_unstable();
        // Spot boundaries.
        let mut groups: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < spots.len() {
            let mut j = i + 1;
            while j < spots.len() && spots[j].0 == spots[i].0 && spots[j].1 == spots[i].1 {
                j += 1;
            }
            if j - i >= 2 {
                groups.push((i, j));
            }
            i = j;
        }
        if groups.is_empty() {
            return;
        }
        let start = (mix(tick, 0x5E7) % groups.len() as u64) as usize;
        let mut budget = TALK_BUDGET;
        for k in 0..groups.len() {
            if budget == 0 {
                break;
            }
            let (a, b) = groups[(start + k) % groups.len()];
            let n = b - a;
            let (code, key, _) = spots[a];
            let attempts = (n / 2).clamp(1, PAIRS_PER_SPOT);
            for t in 0..attempts {
                if budget == 0 {
                    break;
                }
                let h = mix(tick ^ key.rotate_left(7), code as u64 * 31 + t as u64);
                let i = (h % n as u64) as usize;
                let j = (i + 1 + ((h >> 20) % (n as u64 - 1)) as usize) % n;
                let (p, q) = (spots[a + i].2, spots[a + j].2);
                if self.try_talk(p, q, code) {
                    budget -= 1;
                }
            }
        }
    }

    pub(super) fn spot_of(&self, id: CitizenId, code: u8) -> Spot {
        let c = &self.citizens[id];
        let setting = [Setting::Venue, Setting::Stadium, Setting::Bench, Setting::Park, Setting::Work, Setting::Home, Setting::Transit, Setting::Stop, Setting::Street][code as usize];
        let place = match &c.activity {
            Activity::Visiting(b) | Activity::Sitting { park: b, .. } => Some(*b),
            Activity::AtHome | Activity::Working => c.inside,
            _ => None,
        };
        Spot { setting, place }
    }

    /// Two people sharing a spot may get talking. True if they did.
    pub(super) fn try_talk(&mut self, a: CitizenId, b: CitizenId, code: u8) -> bool {
        let tick = self.clock.tick;
        let (Some(ca), Some(cb)) = (self.citizens.get(a), self.citizens.get(b)) else { return false };
        if a == b || !may_talk(ca, cb) || (ca.household.is_some() && ca.household == cb.household) {
            return false;
        }
        let spot = self.spot_of(a, code);
        let tie = self.social.circles.get(&a).and_then(|c| c.tie(b));
        if tie.is_some_and(|t| tick < t.last + PAIR_COOLDOWN) {
            return false;
        }
        let soc = (crate::places::traits(ca.seed)[0] + crate::places::traits(cb.seed)[0]) * 0.5;
        let mut chance = spot.setting.chattiness() * (0.35 + 1.1 * soc);
        // At home: a guest talks with the hosts; neighbours rarely meet.
        if spot.setting == Setting::Home && !matches!(ca.activity, Activity::Visiting(_)) && !matches!(cb.activity, Activity::Visiting(_)) {
            chance *= 0.06;
        }
        if let Some(t) = tie {
            let bond = t.bond();
            if bond.is_friendly() {
                chance *= 1.0 + 2.0 * t.familiarity;
            } else if bond == Bond::Enemy {
                // Enemies keep apart, unless the drink does the talking.
                chance *= 0.3 + ca.drunk.max(cb.drunk);
            } else {
                chance *= 1.0 + t.familiarity;
            }
        }
        chance *= 1.0 + 0.8 * ca.drunk.max(cb.drunk);
        if hash01(pair_key(ca.seed, cb.seed), tick, 0x7A1C) >= chance.min(0.9) {
            return false;
        }
        self.converse(a, b, spot);
        true
    }
}
