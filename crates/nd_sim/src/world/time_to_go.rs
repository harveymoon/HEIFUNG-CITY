//! [r45-crowd] Time to go (`time_to_go::Cue`): when it comes on to rain, at the
//! last light on a beach and when a park shuts, the people sitting there pack
//! up and leave, each at a moment of their own, residents and visitors alike.
//! (Everybody on a beach used to go in the one minute of 19:00, and nobody for
//! rain: 90 minutes into a storm 210 of 369 people were still on their
//! towels.) Most go home; in the rain some wait it out under a roof nearby.
//! Whoever is on the way there turns around. The crowd a beach is only
//! reckoned to have (`BeachState::visitors`), its towels and the trades'
//! umbrellas go, and come back, by the same rule (`World::sand_packed`).

use super::*;
use crate::hash::{hash01, FastMap, FastSet};
use crate::time_to_go::Cue;
use crate::tourism::{AttractionKind, TouristState};

/// The share of those the rain drives off who wait it out under a roof...
const UNDER_ROOFS: f32 = 0.35;
/// ...this near, meters...
const ROOF_REACH: f32 = 90.0;
/// ...as many under each...
const UNDER_ONE: usize = 8;
/// ...for this long, minutes.
const WAIT_IT_OUT: (f32, f32) = (30.0, 50.0);
/// Whoever still turns up after the last have gone is sent on every so many
/// minutes; and as often the crowd on the sand is reckoned again as it goes
/// and comes back.
const LATE_COMERS: u64 = 10;
/// Someone this near to a park's walkways is in it, meters; and the side of
/// the squares of the map a park is found by.
const ON_ITS_WAYS: f32 = 8.0;
const PARK_SQUARE: f32 = 32.0;
const EASE_EVERY: u64 = 5;

impl World {
    /// What sends people away from park (or beach) `b` now, and for how many
    /// minutes it has.
    fn cue_at(&self, b: BuildingId) -> Option<(Cue, u64)> {
        let minute = self.clock.minute_of_day();
        let since = |hour: f32| (minute + 1440 - (hour * 60.0) as u64) % 1440;
        let rain = self.weather.rain;
        let wet = rain.cue.map(|c| (c, self.clock.tick.saturating_sub(rain.since)));
        let beach = self.buildings.get(b).and_then(|x| self.lots.get(x.lot)).is_some_and(|l| l.shore.beach);
        let dusk = (beach && crate::shore::beach_dark(minute as f32 / 60.0)).then(|| (Cue::Dusk, since(crate::shore::BEACH_DUSK)));
        let shut = (!self.park_open_now(b)).then(|| (Cue::Closing, since(self.park_hours(b).close as f32)));
        // (The one that has sent most of them away.)
        [wet, dusk, shut].into_iter().flatten().min_by(|x, y| x.0.still_there(x.1).total_cmp(&y.0.still_there(y.1)))
    }

    fn their_moment(&self, cue: Cue, minutes: u64, seed: u64) -> bool {
        cue.gone(minutes, hash01(seed, self.clock.tick.saturating_sub(minutes), 0x60_0E))
    }

    /// Is the weather such that nobody sets out to sit in a park (on the
    /// sand: any rain)?
    pub(super) fn too_wet_out(&self, beach: bool) -> bool {
        self.weather.rain.cue.is_some_and(|c| beach || c != Cue::Drizzle)
    }

    /// Would whoever has `seed` go and sit in a park now, for the rain? Not
    /// while it falls (but for the few who don't mind a drizzle); after it
    /// each is ready to again at a moment of their own.
    pub(super) fn sits_out(&self, seed: u64) -> bool {
        let rain = self.weather.rain;
        hash01(seed, rain.since, 0x51_75) < rain.out_now(self.clock.tick)
    }

    /// How much of the sand is packed away, in quarters: towels, loungers'
    /// cushions and umbrellas, with the people whose they are (`Rain::out_now`),
    /// and all of it for the night.
    pub fn sand_packed(&self) -> u8 {
        if crate::shore::umbrellas_down(self.clock.minute_of_day() as f32 / 60.0) {
            return 4;
        }
        ((1.0 - self.weather.rain.out_now(self.clock.tick)) * 4.0).round() as u8
    }

    /// Every minute: everybody whose moment it is packs up.
    pub(super) fn pack_up(&mut self) {
        let tick = self.clock.tick;
        self.weather.watch_the_rain(tick);
        let rain = self.weather.rain;
        let (hour, minute) = (self.clock.hour() as u8, self.clock.minute_of_day() % 60);
        // (Most are on their way within half an hour: every minute then,
        // later for the few who still come.)
        let evening = minute <= Cue::Dusk.last() && [crate::shore::BEACH_DUSK as u8, crate::parks::PARK_CLOSES_AT_DUSK, crate::parks::PARK_CLOSES].contains(&hour);
        if evening || rain.cue.is_some_and(|c| tick - rain.since <= c.last()) || tick % LATE_COMERS == 0 {
            self.send_them_home();
        }
        if tick % EASE_EVERY == 0 {
            self.ease_the_sand();
        }
    }

    fn send_them_home(&mut self) {
        let mut cues: FastMap<BuildingId, Option<(Cue, u64)>> = FastMap::default();
        let mut go: Vec<(CitizenId, BuildingId, Cue)> = Vec::new();
        // In the rain those on their feet there too, and who strolls there:
        // the park whose ground the walk's node nearest to `p` is on. (Looked
        // up for those whose moment has come, and only near a park.)
        let rain = self.weather.rain;
        let square = |p: Vec2| ((p.x / PARK_SQUARE).floor() as i32, (p.y / PARK_SQUARE).floor() as i32);
        let mut near_a_park: FastSet<(i32, i32)> = FastSet::default();
        for l in self.lots.values().filter(|l| rain.cue.is_some() && l.park.is_some()) {
            let (lo, hi) = crate::geom::bounds(&l.polygon);
            let (a, b) = (square(lo - 2.0 * ON_ITS_WAYS), square(hi + 2.0 * ON_ITS_WAYS));
            near_a_park.extend((a.0..=b.0).flat_map(|x| (a.1..=b.1).map(move |y| (x, y))));
        }
        let park_at = |p: Vec2, seed: u64| {
            let cue = rain.cue.filter(|&c| near_a_park.contains(&square(p)) && self.their_moment(c, self.clock.tick.saturating_sub(rain.since), seed));
            let lot = self.walk.nodes[cue.and_then(|_| self.walk.nearest_within(p, ON_ITS_WAYS))? as usize].lot?;
            self.lots.get(lot).filter(|l| l.park.is_some())?.building
        };
        for (id, c) in self.citizens.iter() {
            let b = match &c.activity {
                Activity::Sitting { park, .. } => Some(*park),
                Activity::Visiting(b) => Some(*b),
                Activity::Traveling { to: Some(b), purpose: Purpose::Sit | Purpose::Visit(LandUse::Park), .. } if c.transit.is_none() => Some(*b),
                Activity::Idle if c.inside.is_none() => park_at(c.pos, c.seed),
                Activity::Traveling { to: None, purpose: Purpose::Wander, path, .. } if c.transit.is_none() => path.last().and_then(|p| park_at(*p, c.seed)),
                _ => None,
            };
            let Some(b) = b else { continue };
            let cue = *cues.entry(b).or_insert_with(|| self.buildings.get(b).filter(|x| x.land_use == LandUse::Park).and_then(|_| self.cue_at(b)));
            // (Who waits it out under a roof there has gone already.)
            if let Some((cue, _)) = cue.filter(|&(cue, minutes)| self.their_moment(cue, minutes, c.seed) && !self.parks.under_roofs.iter().any(|x| x.0 == id)) {
                go.push((id, b, cue));
            }
        }
        let stay = if go.iter().any(|g| g.2 == Cue::Dusk) { self.around_the_bonfires() } else { Vec::new() };
        let mut roofs: Option<Vec<Vec2>> = None;
        for (id, b, cue) in go {
            if cue != Cue::Dusk || !stay.contains(&id) {
                self.pack_and_go(id, b, cue, &mut roofs);
            }
        }
        // Visitors out in the open.
        let beach_dusk = crate::shore::beach_dark(self.clock.minute_of_day() as f32 / 60.0);
        let tick = self.clock.tick;
        let wet = rain.cue.map(|c| (c, tick - rain.since));
        let dusk = (Cue::Dusk, (self.clock.minute_of_day() + 1440 - (crate::shore::BEACH_DUSK * 60.0) as u64) % 1440);
        if wet.is_none() && !beach_dusk {
            return;
        }
        let gone: Vec<crate::tourism::TouristId> = self
            .tourism
            .tourists
            .iter()
            .filter(|(_, t)| match t.state {
                TouristState::Sightseeing { kind, until } if until > tick && kind.in_the_open() => {
                    wet.is_some_and(|(c, m)| self.their_moment(c, m, t.seed)) || (beach_dusk && kind == AttractionKind::Beach && self.their_moment(dusk.0, dusk.1, t.seed))
                }
                _ => false,
            })
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            let t = &mut self.tourism.tourists[id];
            if let TouristState::Sightseeing { until, .. } = &mut t.state {
                *until = tick;
            }
            t.next_tick = tick;
        }
    }

    /// Who stays on a beach after dark: the grown-ups nearest to tonight's
    /// fire (`beach_fires`).
    fn around_the_bonfires(&self) -> Vec<CitizenId> {
        let mut near: Vec<(BuildingId, f32, CitizenId)> = Vec::new();
        for (id, c) in self.citizens.iter() {
            let Activity::Sitting { park, at } = c.activity else { continue };
            let Some(b) = self.shore.beach_anchor(park).filter(|_| c.is_adult()) else { continue };
            if let Some(fire) = self.shore.beaches.get(&b).and_then(|s| s.fire) {
                near.push((b, at.distance(fire), id));
            }
        }
        near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        near.chunk_by(|a, b| a.0 == b.0).flat_map(|g| g.iter().take(crate::shore::BONFIRE_GROUP).map(|x| x.2)).collect()
    }

    /// Citizen `id` packs up at `b`, or turns around on the way there. The
    /// bike that stood by them goes along: ridden, or wheeled on foot; with
    /// who takes a bus, a train or a car it comes home too (`step_bikes`),
    /// and does not wait for that on the sand.
    fn pack_and_go(&mut self, id: CitizenId, b: BuildingId, cue: Cue, roofs: &mut Option<Vec<Vec2>>) {
        let by_them = self.vehicles.bikes.parked_pos(id).is_some_and(|p| p.distance(self.citizens[id].pos) < crate::bike_parking::AT_DOOR);
        self.go_home_or_under_a_roof(id, b, cue, roofs);
        let Some(c) = self.citizens.get(id).filter(|c| by_them && c.mode != TravelMode::Bike) else { return };
        match c.activity {
            Activity::Idle => {}
            Activity::Traveling { .. } if c.transit.is_none() => self.vehicles.bikes.take(id, self.clock.tick),
            _ => self.vehicles.bikes.home(id),
        }
    }

    /// Home, or under a roof nearby until the rain lets up.
    fn go_home_or_under_a_roof(&mut self, id: CitizenId, b: BuildingId, cue: Cue, roofs: &mut Option<Vec<Vec2>>) {
        let tick = self.clock.tick;
        let (seed, home, pos, there) = {
            let c = &self.citizens[id];
            (c.seed, c.home, c.pos, matches!(c.activity, Activity::Sitting { .. } | Activity::Idle))
        };
        if there && cue.wet() && hash01(seed, tick, 0x200F) < UNDER_ROOFS {
            let roofs = roofs.get_or_insert_with(|| self.roofs());
            if let Some(roof) = self.roof_near(roofs, pos) {
                let until = tick + (WAIT_IT_OUT.0 + (WAIT_IT_OUT.1 - WAIT_IT_OUT.0) * hash01(seed, tick, 0x201F)) as u64;
                if self.walk_to_stand(id, roof, until, "Everything's soaked. I'll wait it out under here.") {
                    self.parks.under_roofs.push((id, roof));
                    return;
                }
            }
        }
        if cue == Cue::Closing {
            self.parks.closing_left_total += 1;
        }
        let name = self.buildings.get(b).map_or_else(String::new, |x| x.name.clone());
        match home {
            Some(_) => self.travel_to(id, home, Purpose::Home),
            None => {
                self.leave_building(id);
                self.wander(id);
            }
        }
        if !self.citizens.contains_key(id) {
            return;
        }
        if matches!(self.citizens[id].activity, Activity::Sitting { .. } | Activity::Visiting(_)) {
            // (No way home from here just now.)
            self.leave_building(id);
            let c = &mut self.citizens[id];
            c.activity = Activity::Idle;
            c.next_decision_tick = tick + LATE_COMERS;
        }
        self.citizens[id].thought = match cue {
            Cue::Storm => "Storm's here. Grab everything and run.".to_string(),
            Cue::Rain => "Rain. Pack it all up.".to_string(),
            Cue::Drizzle => "It's starting to rain. Time to go.".to_string(),
            Cue::Dusk => "Getting dark. Time to head home.".to_string(),
            Cue::Closing => format!("{name} is closing for the night."),
        };
    }

    /// The roofs there are to stand under: the ends of footbridges, over the
    /// sidewalk, and stations' doors.
    fn roofs(&self) -> Vec<Vec2> {
        let bridges = self.walk.footbridges.iter().flat_map(|f| [0, 1].map(|i| f.top[i] + (f.top[i] - f.top[1 - i]).normalize_or_zero() * 0.4));
        let stations = self.buildings.iter().filter(|(_, b)| b.operating() && (b.metro || b.rail.as_ref().is_some_and(|r| r.kind.is_passenger()))).filter_map(|(id, _)| self.building_entrance(id));
        bridges.chain(stations).collect()
    }

    /// The nearest of `roofs` to `p`, in reach, with room for one more.
    fn roof_near(&self, roofs: &[Vec2], p: Vec2) -> Option<Vec2> {
        let there = |r: Vec2| self.parks.under_roofs.iter().filter(|x| x.1.distance_squared(r) < 1.0).count();
        roofs.iter().copied().filter(|r| r.distance(p) < ROOF_REACH && there(*r) < UNDER_ONE).min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
    }

    /// The crowds the beaches are reckoned to have, their towels and the
    /// trades' umbrellas, while the rain sends them in and as they come back.
    fn ease_the_sand(&mut self) {
        // Those under a roof go on once it is dry, or when they gave up.
        let dry = self.weather.rain.cue.is_none();
        let tick = self.clock.tick;
        let mut under = std::mem::take(&mut self.parks.under_roofs);
        under.retain(|&(id, _)| {
            let Some(c) = self.citizens.get_mut(id) else { return false };
            let waits = matches!(c.activity, Activity::Idle | Activity::Traveling { purpose: Purpose::Wander, .. }) && c.next_decision_tick > tick;
            if waits && dry && matches!(c.activity, Activity::Idle) {
                c.next_decision_tick = tick + 1 + (hash01(c.seed, tick, 0x202F) * 9.0) as u64;
                return false;
            }
            waits
        });
        self.parks.under_roofs = under;
        if self.weather.rain.out_now(tick) < 0.99 || self.weather.rain.cue.is_some() {
            self.reckon_beach_crowds();
        }
        self.furl_umbrellas();
    }
}
