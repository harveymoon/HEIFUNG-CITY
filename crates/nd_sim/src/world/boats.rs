//! [r18-water] Private boats at work (`crate::boats`): the marinas' let
//! berths kept filled with their owners' boats, the trips planned and the
//! boats moved out and home. Every choice is a hash of the boat and the
//! tick; nothing here draws from the world's random stream.

use super::*;
use crate::boats::*;
use crate::boats::Purpose;
use crate::ports::{Port, PortKind};

/// Boats kept at one waterfront home's dock, at most.
const HOME_BOATS: u16 = 3;

fn bkey(b: BuildingId) -> u64 {
    slotmap::Key::data(&b).as_ffi()
}

fn hkey(h: crate::citizens::HouseholdId) -> u64 {
    slotmap::Key::data(&h).as_ffi()
}

/// Minutes between departure rounds.
const ROUND: u64 = 10;
/// Minutes ashore after a trip before the same boat goes out again.
const REST: u64 = 90;

/// The way from the centre toward `d`, in words: "north", "south-east".
pub fn compass_word(d: Vec2) -> &'static str {
    // North is -y on the map (as `nd_app::drive::bearing`), east +x.
    let deg = d.x.atan2(-d.y).to_degrees().rem_euclid(360.0);
    const P: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
    P[((deg + 22.5) / 45.0) as usize % 8]
}

fn rotate(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

impl World {
    /// [r18-water] The households that keep a boat at each open marina, in
    /// berth order, with the fee each pays a day: the rich living within
    /// `MARINA_CATCHMENT` of it, nearest first; a large marina also takes
    /// yachts from the rich anywhere in town. (Shared by the berth fees,
    /// `waterfront_daily`, and the boats, `sync_private_boats`.)
    pub(super) fn marina_owners(&self) -> Vec<(BuildingId, Vec<(crate::citizens::HouseholdId, f32)>)> {
        use super::waterfront::{BERTH_FEE, MARINA_CATCHMENT, YACHT_FEE};
        let docks: Vec<(BuildingId, PortKind, Vec2)> = self.ports.ports.values().filter(|p| p.kind.is_marina()).filter_map(|p| p.building.map(|b| (b, p.kind, p.center))).collect();
        if docks.is_empty() {
            return Vec::new();
        }
        let rich: Vec<(crate::citizens::HouseholdId, Vec2)> = self
            .households
            .iter()
            .filter(|(h, _)| self.household_class(*h) == Tier::High)
            .filter_map(|(h, hh)| hh.home.and_then(|b| self.building_lot(b)).map(|l| (h, l.center)))
            .collect();
        let mut out = Vec::new();
        for (b, kind, at) in docks {
            if self.buildings.get(b).and_then(|x| x.business.as_ref()).is_none_or(|z| z.closed) {
                continue;
            }
            let berths = kind.berths() as usize;
            let mut near: Vec<(f32, crate::citizens::HouseholdId)> = rich.iter().map(|(h, p)| (p.distance(at), *h)).filter(|(d, _)| *d <= MARINA_CATCHMENT).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut owners: Vec<(crate::citizens::HouseholdId, f32)> = near.into_iter().take(berths).map(|(_, h)| (h, BERTH_FEE)).collect();
            if kind == PortKind::MarinaLarge {
                let yachts = (rich.len() / 12).min(berths.saturating_sub(owners.len()));
                let mut far: Vec<crate::citizens::HouseholdId> = rich.iter().map(|(h, _)| *h).filter(|h| !owners.iter().any(|o| o.0 == *h)).collect();
                far.sort_by_key(|h| crate::hash::mix2(slotmap::Key::data(h).as_ffi(), slotmap::Key::data(&b).as_ffi()));
                owners.extend(far.into_iter().take(yachts).map(|h| (h, YACHT_FEE)));
            }
            out.push((b, owners));
        }
        out
    }

    /// What the marinas are (where, what kind, open or not), for knowing
    /// when the boats need keeping in step.
    pub(super) fn boats_key(&self) -> u64 {
        let mut k = 0xB0A7_u64;
        for p in self.ports.ports.values().filter(|p| p.kind.is_marina() || p.kind.is_ferry()) {
            let b = p.building.map_or(0, bkey);
            let open = p.building.and_then(|x| self.buildings.get(x)).and_then(|x| x.business.as_ref()).is_some_and(|z| !z.closed);
            k = crate::hash::mix2(k, b ^ (p.kind as u64) << 56 ^ (open as u64) << 55 ^ (p.pier[1].x.to_bits() as u64) << 20 ^ p.pier[1].y.to_bits() as u64);
        }
        for (b, j) in &self.shore.jetties {
            if j.kind == crate::shore::JettyKind::Pier {
                k = crate::hash::mix2(k, bkey(*b) ^ 0x91E2);
            }
        }
        for b in self.shore.beaches.keys() {
            k = crate::hash::mix2(k, bkey(*b) ^ 0xBEAC);
        }
        k
    }

    /// The places boats go: restaurant piers, the water off the beaches,
    /// the other marinas.
    fn find_boat_spots(&self) -> Vec<Spot> {
        let land = &self.landscape;
        let mut spots = Vec::new();
        for (b, j) in &self.shore.jetties {
            if j.kind != crate::shore::JettyKind::Pier {
                continue;
            }
            let at = j.tip + j.seaward * 6.0;
            if land.is_water(at) {
                let name = self.buildings.get(*b).map_or_else(|| "a restaurant".to_string(), |x| x.name.clone());
                spots.push(Spot { purpose: Purpose::Lunch, at, name: format!("{name}'s pier"), building: Some(*b) });
            }
        }
        for b in self.shore.beaches.keys() {
            let Some(lot) = self.building_lot(*b) else { continue };
            let sea = lot.shore.seaward;
            if sea.length_squared() < 0.5 {
                continue;
            }
            // Out from the middle of the beach to the water, then on a
            // swim's way further: where a boat anchors.
            let mut p = lot.center;
            let mut d = 0.0;
            while d < 300.0 && !land.is_water(p) {
                p += sea * 5.0;
                d += 5.0;
            }
            let at = p + sea * 35.0;
            if land.is_water(p) && land.is_water(at) && land.is_water(at + sea * 10.0) {
                let name = self.buildings.get(*b).map_or_else(|| "the beach".to_string(), |x| x.name.clone());
                spots.push(Spot { purpose: Purpose::Swim, at, name: format!("off {name}"), building: Some(*b) });
            }
        }
        for p in self.ports.ports.values() {
            if !p.kind.is_marina() {
                continue;
            }
            let Some(b) = p.building else { continue };
            let at = p.pier[1] + p.seaward * 16.0;
            if land.is_water(at) {
                let name = self.buildings.get(b).map_or_else(|| "a marina".to_string(), |x| x.name.clone());
                spots.push(Spot { purpose: Purpose::Visit, at, name, building: Some(b) });
            }
        }
        spots
    }

    /// Keep the boats in step with the marinas and the waterfront homes:
    /// a boat on every marina berth let (its owner's) and at the docks of
    /// the households on the water who keep one; none where a berth is no
    /// longer let, the owner has moved or the marina is gone. A boat out on
    /// a trip keeps its berth until it is home.
    pub(super) fn sync_private_boats(&mut self) {
        type Want = (crate::citizens::HouseholdId, MarinaBerth, Mooring, Option<[Vec2; 2]>, Option<BoatKind>);
        self.boats.key = self.boats_key();
        self.boats.spots = self.find_boat_spots();
        self.boats.synced_day = Some(self.clock.day());
        let owners = self.marina_owners();
        let mut wanted: BTreeMap<(BuildingId, u16), Want> = BTreeMap::new();
        let mut has_boat: std::collections::BTreeSet<crate::citizens::HouseholdId> = Default::default();
        for (b, list) in &owners {
            let Some(port) = self.ports.port_of(*b) else { continue };
            if !port.works() {
                continue;
            }
            let (_, berths) = marina_layout(port, &self.landscape);
            for (i, (h, _)) in list.iter().enumerate().take(berths.len()) {
                wanted.insert((*b, i as u16), (*h, berths[i], Mooring::Marina, None, None));
                has_boat.insert(*h);
            }
        }
        // Households living on the water keep a boat at their own dock:
        // every rich one, half the comfortable, a few of the rest (a jet
        // ski or a small fishing boat); three a home at most.
        let homes: BTreeMap<BuildingId, crate::zoning::LotId> = self
            .lots
            .iter()
            .filter(|(_, l)| l.land_use == LandUse::Residential && l.shore.is_waterfront() && !l.shore.beach)
            .filter_map(|(id, l)| l.building.filter(|b| self.buildings.get(*b).is_some_and(|x| x.operating())).map(|b| (b, id)))
            .collect();
        if !homes.is_empty() {
            let mut living: BTreeMap<BuildingId, Vec<crate::citizens::HouseholdId>> = BTreeMap::new();
            for (h, hh) in self.households.iter() {
                if let Some(b) = hh.home.filter(|b| homes.contains_key(b)) {
                    living.entry(b).or_default().push(h);
                }
            }
            for (b, list) in living {
                let lot = &self.lots[homes[&b]];
                let mut slot = 0u16;
                for h in list {
                    if slot >= HOME_BOATS {
                        break;
                    }
                    if has_boat.contains(&h) {
                        continue;
                    }
                    let roll = crate::hash::mix2(hkey(h), 0xB0A7) % 6;
                    let tier = self.household_class(h);
                    let keeps = match tier {
                        Tier::High => true,
                        Tier::Mid => roll < 3,
                        Tier::Low => roll == 0,
                    };
                    if !keeps {
                        continue;
                    }
                    let seed = crate::hash::mix2(crate::hash::mix2(bkey(b), slot as u64), hkey(h));
                    // Its kind (a cheap one for the poorer), or a jet ski
                    // where the water is too tight.
                    let mut kind = match tier {
                        Tier::Low => if seed % 2 == 0 { BoatKind::FishingBoat } else { BoatKind::JetSki },
                        _ => kind_for_berth(seed, false),
                    };
                    let mut found = home_berth(lot, &self.landscape, slot, kind);
                    if found.is_none() {
                        kind = BoatKind::JetSki;
                        found = home_berth(lot, &self.landscape, slot, kind);
                    }
                    let Some((berth, jetty, _)) = found else { break };
                    wanted.insert((b, slot), (h, berth, Mooring::Home, Some(jetty), Some(kind)));
                    has_boat.insert(h);
                    slot += 1;
                }
            }
        }
        // Gone: a berth no longer let (or let to someone else), unless the
        // boat is out; a boat whose dock has gone goes with it.
        let ids: Vec<BoatId> = self.boats.boats.keys().collect();
        for id in ids {
            let b = &self.boats.boats[id];
            // [r18-eboats] The emergency boats are kept by `sync_station_boats`.
            if !b.mooring.is_private() {
                continue;
            }
            let keep = match wanted.get(&(b.dock, b.slot)) {
                Some(w) => w.0 == b.owner && w.2 == b.mooring,
                None => false,
            };
            let dock_gone = !self.buildings.contains_key(b.dock) || (b.mooring == Mooring::Marina && self.ports.port_of(b.dock).is_none());
            if !keep && (b.trip.is_none() || dock_gone) {
                self.boats.boats.remove(id);
            }
        }
        for ((dock, slot), (owner, berth, mooring, jetty, kind)) in wanted {
            match self.boats.at_berth(dock, slot) {
                Some(id) => {
                    let boat = &mut self.boats.boats[id];
                    if boat.owner == owner && boat.trip.is_none() {
                        boat.berth = berth.pos;
                        boat.berth_yaw = berth.yaw;
                        boat.jetty = jetty;
                    }
                }
                None => {
                    let seed = crate::hash::mix2(crate::hash::mix2(bkey(dock), slot as u64), hkey(owner));
                    let kind = kind.unwrap_or_else(|| kind_for_berth(seed, berth.yacht));
                    let name = boat_name(seed, kind);
                    self.boats.boats.insert(Boat { kind, name, owner, dock, slot, mooring, jetty, berth: berth.pos, berth_yaw: berth.yaw, seed, trip: None, trips: 0, last_home: 0, port: None, duty: None, barge: None });
                }
            }
        }
    }

    /// Midnight: the day's count moved to yesterday's, the boats kept in
    /// step with the berths let today.
    pub(super) fn daily_private_boats(&mut self) {
        let b = &mut self.boats;
        b.trips_yesterday = b.trips_today;
        b.trips_today = 0;
        b.most_out_today = 0;
        if !self.ports.ports.values().any(|p| p.kind.is_marina()) && self.boats.boats.is_empty() {
            return;
        }
        self.sync_private_boats();
    }

    /// Every tick: boats under way moved; every ten minutes, owners who
    /// fancy a trip set out.
    pub(super) fn step_private_boats(&mut self) {
        let tick = self.clock.tick;
        if self.boats.synced_day.is_none() || (tick % 60 == 17 && self.boats_key() != self.boats.key) {
            if self.ports.ports.values().any(|p| p.kind.is_marina()) || !self.boats.boats.is_empty() {
                self.sync_private_boats();
            } else {
                self.boats.synced_day = Some(self.clock.day());
            }
        }
        if self.boats.boats.is_empty() {
            return;
        }
        let mpt = self.config.traffic_seconds_per_tick;
        // [r18-eboats] A boat on fire stops where it is.
        let burning: Vec<BoatId> = self.services.active().filter_map(|i| i.afloat).collect();
        for (id, b) in self.boats.boats.iter_mut() {
            let kind = b.kind;
            if !b.mooring.is_private() || (!burning.is_empty() && burning.contains(&id)) {
                continue;
            }
            let Some(t) = b.trip.as_mut() else { continue };
            t.prev_s = t.s;
            let len = t.length();
            // Dead slow near the marina, cruising speed beyond.
            let near_home = t.s < SLOW_ZONE;
            let v = if near_home { SLOW_MPS } else { kind.cruise_mps() } * mpt;
            match t.leg {
                Leg::Out => {
                    if tick >= t.turn_by {
                        t.leg = Leg::Back;
                        t.prev_s = t.s;
                    } else {
                        t.s = (t.s + v).min(len);
                        if t.s >= len - 1e-3 {
                            t.leg = Leg::Stay;
                        }
                    }
                }
                Leg::Stay => {
                    if t.stay == 0 || tick >= t.turn_by {
                        t.leg = Leg::Back;
                    } else {
                        t.stay -= 1;
                    }
                }
                Leg::Back => {
                    t.s = (t.s - v).max(0.0);
                    if t.s <= 0.0 {
                        b.trip = None;
                        b.last_home = tick;
                    }
                }
            }
        }
        if tick % ROUND == 3 {
            self.boats_set_out();
        }
        let out = self.boats.out() as u32;
        self.boats.most_out_today = self.boats.most_out_today.max(out);
    }

    /// The chance (per ten-minute round) that a boat at its berth sets out
    /// now: more at weekends and late morning, less in cloud, wind and
    /// cold, none in a storm or out of hours.
    pub fn boat_outing_chance(&self) -> f32 {
        let minute = self.clock.minute_of_day() as u32;
        let weekend = self.clock.day() % 7 >= 5;
        let first = if weekend { WEEKEND_FIRST_OUT } else { FIRST_OUT };
        if minute < first || minute > LAST_OUT {
            return 0.0;
        }
        let w = &self.weather;
        if w.spell == crate::weather::Spell::Storm || w.temp_c < 3.0 || w.wind_ms() > 16.0 {
            return 0.0;
        }
        let mut fine = 1.0;
        if w.cloud > 0.75 {
            fine *= 0.45;
        } else if w.cloud > 0.5 {
            fine *= 0.8;
        }
        if w.wind_ms() > 11.0 {
            fine *= 0.4;
        }
        if w.temp_c < 12.0 {
            fine *= 0.4;
        } else if w.temp_c > 22.0 {
            fine *= 1.2;
        }
        if w.spell == crate::weather::Spell::HeatWave {
            fine *= 1.2;
        }
        // Trips a boat makes a day in fine weather, spread over the
        // rounds of the day's window, with a late-morning peak.
        let per_day = if weekend { 2.0 } else { 0.7 };
        let rounds = (LAST_OUT - first) as f32 / ROUND as f32;
        let hour = minute / 60;
        let shape = match hour {
            7..=8 => 0.8,
            9..=12 => 1.35,
            13 => 1.0,
            _ => 0.55,
        };
        per_day / rounds * shape * fine
    }

    pub(in crate::world) fn boats_set_out(&mut self) {
        let chance = self.boat_outing_chance();
        if chance <= 0.0 {
            return;
        }
        let tick = self.clock.tick;
        let today = self.clock.day();
        let mut out = self.boats.out();
        if out >= MAX_OUT {
            return;
        }
        let mut per_dock: BTreeMap<BuildingId, usize> = BTreeMap::new();
        for b in self.boats.boats.values().filter(|b| b.trip.is_some()) {
            *per_dock.entry(b.dock).or_insert(0) += 1;
        }
        // [RS4] A boat on fire at its berth stays there: a trip would make
        // the fire "out on the water" (`afloat_out`), for a fireboat only.
        let burning: Vec<BoatId> = self.services.active().filter_map(|i| i.afloat).collect();
        let ready: Vec<BoatId> = self
            .boats
            .boats
            .iter()
            .filter(|(id, _)| !burning.contains(id))
            .filter(|(_, b)| b.mooring.is_private() && b.trip.is_none() && (b.last_home / 1440 != today || tick >= b.last_home + REST))
            .filter(|(_, b)| self.households.contains_key(b.owner))
            .filter(|(_, b)| (crate::hash::mix2(b.seed, tick) % 100_000) as f32 / 100_000.0 < chance)
            .map(|(id, _)| id)
            .collect();
        for id in ready {
            if out >= MAX_OUT {
                break;
            }
            let (dock, seed) = {
                let b = &self.boats.boats[id];
                (b.dock, b.seed)
            };
            let port = match self.boats.boats[id].mooring {
                Mooring::Marina => {
                    let Some(port) = self.ports.port_of(dock).filter(|p| p.works()).cloned() else { continue };
                    let cap = (port.kind.berths() as usize).div_ceil(2);
                    if per_dock.get(&dock).copied().unwrap_or(0) >= cap {
                        continue;
                    }
                    Some(port)
                }
                Mooring::Home => None,
                Mooring::Station | Mooring::Works => continue,
            };
            let h = crate::hash::mix2(seed ^ 0x7219, tick);
            let Some(trip) = self.plan_boat_trip(id, port.as_ref(), h) else { continue };
            let b = &mut self.boats.boats[id];
            b.trip = Some(trip);
            b.trips += 1;
            self.boats.trips_today += 1;
            *per_dock.entry(dock).or_insert(0) += 1;
            out += 1;
        }
    }

    /// A trip for boat `id` from its marina `port`, or None when there is
    /// no time left today or no water to go on.
    fn plan_boat_trip(&self, id: BoatId, port: Option<&Port>, h: u64) -> Option<Trip> {
        let b = self.boats.boats.get(id)?;
        let kind = b.kind;
        let (exit, seaward) = match port {
            Some(port) => way_out(port, &self.landscape, b.berth, b.berth_yaw, kind),
            None => way_out_home(b.berth, b.berth_yaw, kind),
        };
        let centre = port.map_or(b.berth, |p| p.center);
        let land = &self.landscape;
        if !exit.iter().all(|p| land.is_water(*p)) {
            return None;
        }
        let from = *exit.last()?;
        let (lo, hi) = kind.range();
        let mut purpose = pick_purpose(kind, h >> 7);
        let mut path: Vec<Vec2> = std::iter::once(b.berth).chain(exit.iter().copied()).collect();
        let mut to = String::new();
        let mut place = None;
        // A place to go: one of the nearest few of its kind in range,
        // reached by water.
        if matches!(purpose, Purpose::Lunch | Purpose::Swim | Purpose::Visit) {
            let mut near: Vec<(f32, usize)> = self.boats.spots.iter().enumerate().filter(|(_, s)| s.purpose == purpose && s.building != Some(b.dock)).map(|(i, s)| (s.at.distance(from), i)).filter(|(d, _)| *d <= hi && *d >= 60.0).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            near.truncate(4);
            let found = if near.is_empty() {
                None
            } else {
                let (_, i) = near[(h >> 21) as usize % near.len()];
                let spot = &self.boats.spots[i];
                land.water_route(from, Some(spot.at)).filter(|r| r.len() >= 2 && crate::geom::path_length(r) <= hi * 1.4).map(|r| (r, spot))
            };
            match found {
                Some((route, spot)) => {
                    path.extend(route.into_iter().skip(1));
                    if path.last().is_some_and(|p| p.distance(spot.at) > 2.0) {
                        path.push(spot.at);
                    }
                    // Each boat its own patch of water there (no two
                    // anchored on the same spot): up to 20 m off it.
                    if purpose != Purpose::Lunch {
                        let a = ((b.seed >> 9) % 628) as f32 / 100.0;
                        let r = 6.0 + ((b.seed >> 19) % 14) as f32;
                        let q = spot.at + Vec2::new(a.cos(), a.sin()) * r;
                        if land.is_water(q) {
                            path.push(q);
                        }
                    }
                    to = spot.name.clone();
                    place = spot.building;
                }
                None => purpose = if kind == BoatKind::Sailboat { Purpose::Sail } else if kind == BoatKind::JetSki { Purpose::JoyRide } else { Purpose::Cruise },
            }
        }
        if to.is_empty() {
            let far = (lo + ((h >> 30) % 1000) as f32 / 1000.0 * (hi - lo)) * if purpose == Purpose::JoyRide { 0.6 } else { 1.0 };
            let mut legs = self.boat_loop(from, seaward, h, far, purpose)?;
            path.append(&mut legs);
            let mid = path[path.len() / 2..].iter().fold(Vec2::ZERO, |a, p| a + *p) / (path.len() - path.len() / 2) as f32;
            let name = match b.mooring {
                Mooring::Marina => self.buildings.get(b.dock).map_or("the marina".to_string(), |x| x.name.clone()),
                Mooring::Home | Mooring::Station | Mooring::Works => "home".to_string(),
            };
            to = match purpose {
                Purpose::Fishing => format!("fishing grounds {} of {name}", compass_word(mid - centre)),
                _ => format!("the open water {} of {name}", compass_word(mid - centre)),
            };
        }
        path.dedup_by(|a, b| a.distance(*b) < 0.5);
        if path.len() < 2 {
            return None;
        }
        // Time: out and back at cruising speed (dead slow near the berth),
        // the stay at the far end; home before dark.
        let len = crate::geom::path_length(&path);
        let mpt = self.config.traffic_seconds_per_tick;
        let slow = SLOW_ZONE.min(len);
        let one_way = (slow / (SLOW_MPS * mpt) + (len - slow) / (kind.cruise_mps() * mpt)).ceil() as u64 + 1;
        let now = self.clock.tick;
        let home_by = (now / 1440) * 1440 + HOME_BY as u64;
        if now + one_way * 2 + 5 > home_by {
            return None;
        }
        let (s0, s1) = purpose.stay();
        let mut stay = s0 + ((h >> 40) % (s1 - s0 + 1) as u64) as u32;
        let room = home_by - now - one_way * 2;
        stay = stay.min(room as u32);
        let turn_by = home_by - one_way;
        Some(Trip { purpose, to, place, path, s: 0.0, prev_s: 0.0, leg: Leg::Out, stay, started: now, turn_by })
    }

    /// A loop out over open water from `start`, about `far` metres out:
    /// tried along a few headings round `seaward`, keeping clear of the
    /// banks, with a dog-leg to one side; a sailing boat tacks, a jet ski
    /// weaves. None when the water is too cramped.
    fn boat_loop(&self, start: Vec2, seaward: Vec2, h: u64, far: f32, purpose: Purpose) -> Option<Vec<Vec2>> {
        let land = &self.landscape;
        let wet = |p: Vec2, dir: Vec2| {
            let side = Vec2::new(-dir.y, dir.x) * 4.0;
            land.is_water(p) && land.is_water(p + side) && land.is_water(p - side)
        };
        let flip = if (h >> 11) % 2 == 0 { 1.0 } else { -1.0 };
        let headings = [0.0, 0.5 * flip, -0.5 * flip, 1.0 * flip, -1.0 * flip, 1.4 * flip, -1.4 * flip];
        for (k, a) in headings.iter().enumerate() {
            let dir = rotate(seaward, *a + ((h >> (k * 3)) % 9) as f32 * 0.04 - 0.16);
            let step = 12.0;
            let mut d = 0.0;
            while d + step <= far && wet(start + dir * (d + step), dir) {
                d += step;
            }
            if d < 36.0 {
                continue;
            }
            let end = start + dir * d;
            let side = Vec2::new(-dir.y, dir.x) * flip;
            let mut pts = Vec::new();
            match purpose {
                Purpose::Sail | Purpose::JoyRide => {
                    // Tacks (or weaves) across the line out.
                    let n = ((d / if purpose == Purpose::Sail { 160.0 } else { 90.0 }) as usize).clamp(2, 10);
                    let width = if purpose == Purpose::Sail { 55.0 } else { 30.0 };
                    for i in 1..=n {
                        let along = start + dir * (d * i as f32 / n as f32);
                        let off = if i == n { 0.0 } else if i % 2 == 1 { width } else { -width };
                        let p = along + side * off;
                        pts.push(if wet(p, dir) { p } else { along });
                    }
                }
                _ => {
                    pts.push(start + dir * (d * 0.5));
                    pts.push(end);
                }
            }
            // A dog-leg to one side at the far end, where there is room.
            let off = (d * 0.35).min(160.0);
            let mut t = 0.0;
            let mut ok = true;
            while t < off {
                t += 10.0;
                if !wet(end + side * t.min(off), side) {
                    ok = false;
                    break;
                }
            }
            if ok && off >= 20.0 {
                pts.push(end + side * off);
            }
            return Some(pts);
        }
        None
    }

    /// [r18-water] The private boats in sight for the renderer and the
    /// API: id, centre, bow heading (unit), speed m/s (0 at rest).
    pub fn boat_poses(&self, f: f32) -> impl Iterator<Item = (BoatId, Vec2, Vec2, f32)> + '_ {
        let mpt = self.config.traffic_seconds_per_tick.max(1e-3);
        self.boats.boats.iter().map(move |(id, b)| {
            let (p, d) = b.pose(f);
            (id, p, d, b.speed_per_tick() / mpt)
        })
    }
}
