//! [r18-eboats] The city's emergency boats: police boats, fireboats and
//! water ambulances (`crate::boats::BoatKind::EMERGENCY`).
//!
//! **Where they are kept.** Not a new placeable: every police station and
//! fire station (any tier) and every hospital (not a clinic) that stands on
//! the water keeps one boat at its own jetty; one a short way inland keeps
//! it at the nearest working dock (a marina, a ferry terminal, a fishing
//! port or the port) within `DOCK_REACH`. The boat is the station's: its
//! crew comes off the station's roster (a station with no crew sends no
//! boat) and the city pays its upkeep at midnight. Harbour police and
//! fireboats are kept at the station on the water in real cities, and a
//! player who wants boats builds a station on the shore: nothing new to
//! learn or place, and every save with a station on the water has them.
//!
//! **Dispatch.** For each call the dispatcher weighs the boat against the
//! road (and the car ferry): the boat sails from its berth to the landing
//! nearest the call (any shore or bank, a dock, a pier, a marina, a ferry
//! terminal), the crew go ashore on foot or with the small unit carried
//! aboard (an e-bike, a stretcher cart); the quicker way wins
//! (`World::try_dispatch`). A fireboat fights a fire on a waterfront
//! building, or aboard a boat, from the water with its monitors; inland its
//! crew go ashore with a portable pump. It also joins a waterfront fire an
//! engine already has. A water ambulance carries its patient back aboard
//! to its hospital; a police boat's crew make the arrest ashore.
//!
//! **Fires aboard.** The residents' boats now and then catch fire, at the
//! berth or out on the water; only a fireboat reaches one out on the water.
//!
//! **Islands.** `island_cover` is each island's quickest emergency reach
//! (a station there, the car ferry, a boat); the report raises an alert for
//! an island with none quick (`ISLAND_QUICK`).
//!
//! Everything is a hash or the clock: nothing here draws from the world's
//! random streams.

use super::*;
use crate::boats::{Boat, BoatId, BoatKind, Duty, DutyPhase, Landing, LandingKind, Leg, Mooring, Trip};
use crate::services::{IncidentKind, ServiceKind, Stage, UnitId, UnitKind, UnitState, Via};

/// Furthest (straight line, metres) a landing may be from the call.
pub const LAND_REACH: f32 = 450.0;
/// The crew ashore: running (m/s) up to `RUN_MAX` metres, beyond that on
/// the small unit carried aboard (an e-bike, a cart).
const RUN_MPS: f32 = 3.0;
const RUN_MAX: f32 = crate::boats::SMALL_UNIT_FROM;
const SMALL_UNIT_MPS: f32 = 7.5;
/// Minutes to crew the boat and cast off, and to make fast and step ashore.
const SCRAMBLE: f32 = 2.0;
const STEP_ASHORE: f32 = 1.0;
/// A way ashore is this much longer than the straight line.
const ASHORE_DETOUR: f32 = 1.25;
/// The boat goes when it beats the road by this many minutes.
pub const BOAT_EDGE: f32 = 3.0;
/// The speed limit a unit under lights averages, as a share of it: over
/// it (others pull aside, it goes through reds), checked against engines
/// on the isl2 test city (the route at 0.8 of the limits said 24 min, the
/// engine took 16).
const SIREN_SHARE: f32 = 1.15;
/// Average speed (m/s) of a unit where only the straight line is known.
const SIREN_MPS: f32 = 11.0;
/// Metres off a building's lot edge a fireboat's monitors reach.
const MONITOR_REACH: f32 = 45.0;
/// Engines a fireboat is worth: working from the water, and with its crew
/// ashore with a portable pump.
pub const FIREBOAT_POWER: f32 = 2.0;
pub const FIREBOAT_ASHORE_POWER: f32 = 0.6;
/// Furthest a station may be from the dock it keeps its boat at.
pub const DOCK_REACH: f32 = 320.0;
/// An island whose quickest help of a kind takes longer than this has the
/// coverage alert.
pub const ISLAND_QUICK: f32 = 20.0;
/// A fireboat joins a waterfront fire that burns this hard, if it can be
/// there within `SUPPORT_MAX` minutes.
const SUPPORT_INTENSITY: f32 = 0.25;
const SUPPORT_MAX: f32 = 30.0;
/// Upkeep a day per boat (crew, fuel, berth), by slot: fire, police,
/// ambulance.
pub const BOAT_UPKEEP: [f32; 3] = [220.0, 140.0, 160.0];
/// Chance a resident's boat catches fire in an hour (an engine bay fire,
/// a galley), more out on the water.
const BOAT_FIRE_RISK: f32 = 6.0e-5;
/// A fire aboard grows this much a minute (a boat burns out in ~2 h).
const BOAT_FIRE_GROWTH: f32 = 0.008;
/// Speed (m/s) leaving and coming alongside.
const BERTH_MPS: f32 = 3.0;
const BERTH_ZONE: f32 = 30.0;

/// A boat the dispatcher could send: which, where it would land, the way
/// there and the minutes until its crew is at the call.
#[derive(Clone, Debug)]
pub struct BoatOffer {
    pub boat: BoatId,
    pub landing: Landing,
    pub path: Vec<Vec2>,
    pub minutes: f32,
}

/// [r18-eboats] One island's quickest emergency reach, by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IslandCover {
    pub island: usize,
    pub name: String,
    pub center: Vec2,
    pub residents: u32,
    pub buildings: u32,
    /// Fire, police, ambulance: the quickest minutes and the way, or None
    /// when nothing reaches it at all.
    pub best: [Option<(f32, Via)>; 3],
}

impl IslandCover {
    /// The kinds (slot) with no quick help.
    pub fn slow(&self) -> Vec<usize> {
        (0..3).filter(|&k| self.best[k].is_none_or(|(m, _)| m > ISLAND_QUICK)).collect()
    }
}

fn slot_word(k: usize) -> &'static str {
    ["fire", "police", "ambulance"][k]
}

impl IslandCover {
    /// "fire 48 min by car ferry, police none, ambulance 9 min by boat".
    pub fn text(&self) -> String {
        (0..3)
            .map(|k| match self.best[k] {
                Some((m, via)) => format!("{} {:.0} min {}", slot_word(k), m, via.label()),
                None => format!("{} none", slot_word(k)),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn station_boat_kind(s: crate::services::ServiceSite) -> Option<BoatKind> {
    match s.kind {
        ServiceKind::Police => Some(BoatKind::PoliceBoat),
        ServiceKind::Fire => Some(BoatKind::Fireboat),
        ServiceKind::Health if s.tier != Tier::Low => Some(BoatKind::WaterAmbulance),
        _ => None,
    }
}

fn kind_of(w: &World, id: u32) -> IncidentKind {
    w.services.incident(id).map_or(IncidentKind::Crime, |i| i.kind)
}

impl World {
    // ── the boats at their stations ────────────────────────────────────────

    /// What the stations and docks are, for knowing when the boats need
    /// placing again.
    fn station_boats_key(&self) -> u64 {
        let mut k = 0xEB0A_u64 ^ self.config.emergency_boats as u64;
        for (id, b) in self.buildings.iter() {
            let Some(s) = b.service else { continue };
            if station_boat_kind(s).is_none() {
                continue;
            }
            let live = b.operating() && !b.is_derelict();
            k = crate::hash::mix2(k, key64(id) ^ (s.tier.index() as u64) << 58 ^ (live as u64) << 57 ^ slotmap::Key::data(&b.lot).as_ffi() << 1);
        }
        for p in self.ports.ports.values() {
            let b = p.building.map_or(0, key64);
            k = crate::hash::mix2(k, b ^ (p.kind as u64) << 56 ^ (p.works() as u64) << 55 ^ (p.pier[1].x.to_bits() as u64) << 20 ^ p.pier[1].y.to_bits() as u64);
        }
        k
    }

    /// Where station `sid` keeps its boat of `kind`: at its own jetty (the
    /// berth, the jetty), else at a dock near it (the berth, the dock).
    fn station_berth(&self, sid: BuildingId, kind: BoatKind) -> Option<(crate::boats::MarinaBerth, Option<[Vec2; 2]>, Option<BuildingId>)> {
        let lot = self.building_lot(sid)?;
        if let Some((berth, jetty, _)) = crate::boats::home_berth(lot, &self.landscape, 0, kind) {
            return Some((berth, Some(jetty), None));
        }
        // Alongside the station's own bank (a quay wall or a short
        // gangway), where a jetty out would not fit (a long fireboat, a
        // narrow river).
        if let Some(q) = self.quay_berth(lot, kind) {
            return Some(q);
        }
        let at = lot.center;
        let mut docks: Vec<(f32, BuildingId)> = self.ports.ports.values().filter(|p| p.works()).filter_map(|p| p.building.map(|b| (p.center.distance(at), b))).filter(|(d, _)| *d <= DOCK_REACH).collect();
        docks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let land = &self.landscape;
        let (l, beam) = kind.size();
        for (_, d) in docks {
            let Some(port) = self.ports.port_of(d) else { continue };
            let [root, tip] = port.pier;
            let len = root.distance(tip);
            if len < 4.0 {
                continue;
            }
            let along = (tip - root) / len;
            let across = Vec2::new(-along.y, along.x);
            let (_, width) = port.kind.pier();
            // Taken berths: the marina's boats, the ferry's berth.
            let taken: Vec<Vec2> = crate::boats::marina_layout(port, land).1.iter().map(|b| b.pos).chain(std::iter::once(port.berth)).collect();
            for side in [-1.0f32, 1.0] {
                for back in [l * 0.5 + 1.0, l * 0.5 + 8.0, l * 1.5 + 4.0] {
                    let p = tip - along * back + across * side * (width * 0.5 + beam * 0.5 + 0.8);
                    let ok = [p, p + along * l * 0.5, p - along * l * 0.5, p + across * side * beam * 0.5, p + across * side * (beam + 6.0)].iter().all(|q| land.is_water(*q));
                    if ok && taken.iter().all(|t| t.distance(p) > l * 0.5 + 5.0) {
                        return Some((crate::boats::MarinaBerth { pos: p, yaw: along.y.atan2(along.x), yacht: false }, None, Some(d)));
                    }
                }
            }
        }
        None
    }

    /// [r18-eboats] Why station `sid` keeps no boat (None when it does,
    /// or is not a kind that would), in words.
    pub fn station_boat_why(&self, sid: BuildingId) -> Option<String> {
        let b = self.buildings.get(sid)?;
        let kind = b.service.and_then(station_boat_kind)?;
        if self.boats.boats.values().any(|x| x.mooring == Mooring::Station && x.dock == sid) {
            return None;
        }
        let lot = self.lots.get(b.lot)?;
        if !self.config.emergency_boats {
            return Some("emergency boats are off".into());
        }
        if !lot.shore.is_waterfront() {
            return Some(format!("not on the water and no working dock within {DOCK_REACH:.0} m"));
        }
        let r = lot.polygon.iter().map(|q| q.distance(lot.center)).fold(0.0f32, f32::max);
        let jetty = crate::shore::plan_jetty(lot, &self.landscape, crate::shore::JettyKind::Pontoon).err().unwrap_or("fits");
        Some(match self.landscape.nearest_shore(lot.center, r + 20.0) {
            None => format!("no waterline within {:.0} m of the middle (jetty: {jetty})", r + 20.0),
            Some(s) if !crate::shore::navigable(s.water.kind, s.water.width) => format!("the water is too narrow for a {} ({:?}, {:.0} m wide; jetty: {jetty})", kind.label(), s.water.kind, s.water.width),
            Some(s) => format!("no room for a {} alongside ({:?}, {:.0} m wide; jetty: {jetty})", kind.label(), s.water.kind, s.water.width),
        })
    }

    /// A berth alongside the bank of station lot `lot`: the boat parallel
    /// to the shore just off it, a short gangway to it.
    fn quay_berth(&self, lot: &Lot, kind: BoatKind) -> Option<(crate::boats::MarinaBerth, Option<[Vec2; 2]>, Option<BuildingId>)> {
        if !lot.shore.is_waterfront() {
            return None;
        }
        let land = &self.landscape;
        let r = lot.polygon.iter().map(|q| q.distance(lot.center)).fold(0.0f32, f32::max);
        let s = land.nearest_shore(lot.center, r + 20.0).filter(|s| crate::shore::navigable(s.water.kind, s.water.width))?;
        let sea = s.seaward;
        let along = Vec2::new(-sea.y, sea.x);
        let (l, beam) = kind.size();
        for off in [beam * 0.5 + 1.5, beam * 0.5 + 4.0, beam * 0.5 + 8.0] {
            let p = s.point + sea * off;
            let ok = [p, p + along * l * 0.5, p - along * l * 0.5, p + sea * beam * 0.5, p - sea * beam * 0.5 + along * l * 0.4, p - sea * beam * 0.5 - along * l * 0.4, p + sea * (beam + 6.0)].iter().all(|q| land.is_water(*q));
            if ok {
                let jetty = [s.point - sea * 3.0, s.point + sea * (off - beam * 0.5)];
                return Some((crate::boats::MarinaBerth { pos: p, yaw: along.y.atan2(along.x), yacht: false }, Some(jetty), None));
            }
        }
        None
    }

    /// [r18-eboats] Every ten minutes (when the stations or the docks
    /// changed): a boat at each station on the water or near a dock, none
    /// where the station is gone or no longer qualifies (a boat on a call
    /// goes with it: its call goes back in the queue).
    pub(in crate::world) fn sync_station_boats(&mut self) {
        let key = self.station_boats_key();
        if self.boats.station_key == key {
            return;
        }
        self.boats.station_key = key;
        let mut wanted: BTreeMap<BuildingId, BoatKind> = BTreeMap::new();
        if self.config.emergency_boats {
            for (id, b) in self.buildings.iter() {
                let Some(kind) = b.service.and_then(station_boat_kind) else { continue };
                if b.operating() && !b.is_derelict() {
                    wanted.insert(id, kind);
                }
            }
        }
        let have: Vec<(BoatId, BuildingId, BoatKind, Vec2, bool)> = self.boats.boats.iter().filter(|(_, b)| b.mooring == Mooring::Station).map(|(id, b)| (id, b.dock, b.kind, b.berth, b.trip.is_some())).collect();
        let mut kept: Vec<BuildingId> = Vec::new();
        for (id, station, kind, berth, out) in have {
            let keep = wanted.get(&station) == Some(&kind) && !kept.contains(&station);
            let place = if keep { self.station_berth(station, kind) } else { None };
            match place {
                Some((b, jetty, port)) => {
                    kept.push(station);
                    let boat = &mut self.boats.boats[id];
                    if !out && b.pos.distance(berth) > 0.5 {
                        boat.berth = b.pos;
                        boat.berth_yaw = b.yaw;
                    }
                    boat.jetty = jetty;
                    boat.port = port;
                }
                None => {
                    self.boats.boats.remove(id);
                }
            }
        }
        for (station, kind) in wanted {
            if kept.contains(&station) {
                continue;
            }
            let Some((b, jetty, port)) = self.station_berth(station, kind) else { continue };
            let seed = crate::hash::mix2(key64(station), 0xEB0A7);
            self.boats.boats.insert(Boat {
                kind,
                name: format!("{} 1", kind.call_sign()),
                owner: HouseholdId::default(),
                dock: station,
                slot: 0,
                mooring: Mooring::Station,
                jetty,
                berth: b.pos,
                berth_yaw: b.yaw,
                seed,
                trip: None,
                trips: 0,
                last_home: 0,
                port,
                duty: None,
                barge: None,
                clear: Default::default(),
                ..Default::default()
            });
        }
    }

    /// [r18-eboats] Midnight: the boats' upkeep.
    pub(in crate::world) fn daily_station_boats(&mut self) {
        let bills: Vec<(f32, String)> = self
            .boats
            .boats
            .values()
            .filter(|b| b.mooring == Mooring::Station)
            .filter_map(|b| b.kind.slot().map(|k| (BOAT_UPKEEP[k], format!("{} at {}", b.kind.label(), self.buildings.get(b.dock).map_or("a station".to_string(), |x| x.name.clone())))))
            .collect();
        for (x, what) in bills {
            self.economy.debit_item(Flow::ServiceUpkeep, x, Item::Named(what));
        }
    }

    /// The way out from an emergency boat's berth to open water.
    fn boat_exit(&self, b: &Boat) -> Vec<Vec2> {
        let land = &self.landscape;
        let (l, beam) = b.kind.size();
        let bow = Vec2::new(b.berth_yaw.cos(), b.berth_yaw.sin());
        let mut pts = vec![b.berth];
        match b.port.and_then(|d| self.ports.port_of(d)) {
            Some(port) => {
                // Off the pier's side, round its tip, out.
                let [root, tip] = port.pier;
                let len = root.distance(tip).max(1.0);
                let along = (tip - root) / len;
                let side = if (b.berth - tip).perp_dot(along) < 0.0 { 1.0 } else { -1.0 };
                let across = Vec2::new(-along.y, along.x) * side;
                for p in [b.berth + across * (beam + 4.0), tip + along * (l * 0.5 + 8.0) + across * (beam + 4.0), tip + along * (l * 0.5 + 8.0) + port.seaward * 15.0] {
                    if land.is_water(p) {
                        pts.push(p);
                    }
                }
            }
            None => {
                // Out from the bank (the jetty's way), then on.
                let sea = b.jetty.map_or(bow, |[r, t]| (t - r).normalize_or(bow));
                if sea.dot(bow) < 0.7 {
                    let off = b.berth + sea * (beam + 6.0);
                    if land.is_water(off) {
                        pts.push(off);
                    }
                }
                let from = *pts.last().unwrap_or(&b.berth);
                let p = from + bow * (l * 0.5 + 10.0);
                if land.is_water(p) {
                    pts.push(p);
                }
            }
        }
        pts
    }

    /// Station `sid` has a crew to send its boat with.
    fn boat_crewed(&self, sid: BuildingId) -> bool {
        self.crewed_units(sid) > 0
    }

    /// At its berth, crewed, ready for a call.
    fn boat_ready(&self, b: &Boat) -> bool {
        b.mooring == Mooring::Station && b.duty.is_none() && b.trip.is_none() && self.boat_crewed(b.dock)
    }

    /// [r18-eboats] Emergency boats ready for a call, per service slot
    /// (fire, police, ambulance).
    pub(in crate::world) fn free_boats(&self) -> [usize; 3] {
        let mut n = [0; 3];
        if self.boats.boats.is_empty() {
            return n;
        }
        for b in self.boats.boats.values().filter(|b| self.boat_ready(b)) {
            if let Some(k) = b.kind.slot() {
                n[k] += 1;
            }
        }
        n
    }

    // ── landings ───────────────────────────────────────────────────────────

    /// Minutes for the crew from the landing to the call.
    fn ashore_minutes(&self, metres: f32) -> f32 {
        if metres <= 0.0 {
            return 0.0;
        }
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        let mps = if metres <= RUN_MAX { RUN_MPS } else { SMALL_UNIT_MPS };
        STEP_ASHORE + metres / (mps * tps)
    }

    /// Minutes under way for `metres` (dead slow leaving and coming in).
    fn boat_sail_minutes(&self, kind: BoatKind, metres: f32) -> f32 {
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        let slow = (BERTH_ZONE * 2.0).min(metres);
        slow / (BERTH_MPS * tps) + (metres - slow) / (kind.cruise_mps() * tps)
    }

    /// Where the shore near `p` is named from: the nearest building.
    fn shore_name(&self, p: Vec2) -> String {
        let near = self.buildings.values().filter_map(|b| self.lots.get(b.lot).map(|l| (l.center.distance_squared(p), b))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, b)| b.name.clone());
        match near {
            Some(n) => format!("the shore by {n}"),
            None => "the shore".to_string(),
        }
    }

    /// Water a boat of `kind` can lie in at `p` (and a little round it).
    fn boat_room(&self, p: Vec2, kind: BoatKind) -> bool {
        let (l, b) = kind.size();
        let r = (l * 0.4).max(b);
        let land = &self.landscape;
        land.is_water(p) && [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y].iter().filter(|d| land.is_water(p + **d * r)).count() >= 3
    }

    /// [r18-eboats] Where a boat of `kind` could put its crew ashore for a
    /// call at `p` (or, for a fireboat at building `fire`'s fire, stand
    /// off it and fight from the water): the shore nearest the call, and
    /// the docks, piers and jetties near it; quickest ashore first.
    pub fn landings_near(&self, p: Vec2, kind: BoatKind, fire: Option<BuildingId>) -> Vec<Landing> {
        let land = &self.landscape;
        let (_, beam) = kind.size();
        let mut out: Vec<Landing> = Vec::new();
        // A fireboat at a fire on the water's edge works from the water.
        if let (BoatKind::Fireboat, Some(b)) = (kind, fire) {
            if let Some(lot) = self.building_lot(b) {
                let r = lot.polygon.iter().map(|q| q.distance(lot.center)).fold(0.0f32, f32::max);
                if let Some(s) = land.nearest_shore(lot.center, r + MONITOR_REACH).filter(|s| crate::shore::navigable(s.water.kind, s.water.width)) {
                    for off in [beam * 0.5 + 6.0, beam * 0.5 + 12.0, beam * 0.5 + 20.0] {
                        let at = s.point + s.seaward * off;
                        if self.boat_room(at, kind) {
                            let name = self.buildings.get(b).map_or_else(|| "the building".to_string(), |x| format!("off {}", x.name));
                            return vec![Landing { kind: LandingKind::OffBuilding, at, shore: s.point, name, ashore: 0.0, building: Some(b) }];
                        }
                    }
                }
            }
        }
        // The nearest shore or bank.
        if let Some(s) = land.nearest_shore(p, LAND_REACH).filter(|s| crate::shore::navigable(s.water.kind, s.water.width)) {
            for off in [beam * 0.5 + 3.0, beam * 0.5 + 8.0, beam * 0.5 + 15.0] {
                let at = s.point + s.seaward * off;
                if self.boat_room(at, kind) {
                    out.push(Landing { kind: LandingKind::Shore, at, shore: s.point, name: self.shore_name(s.point), ashore: s.point.distance(p) * ASHORE_DETOUR, building: None });
                    break;
                }
            }
        }
        // Docks: ferry terminals, marinas, quays.
        for port in self.ports.ports.values() {
            let Some(b) = port.building else { continue };
            let gate = port.front_mid();
            if gate.distance(p) > LAND_REACH {
                continue;
            }
            let at = port.pier[1] + port.seaward * (beam * 0.5 + 4.0);
            if !self.boat_room(at, kind) {
                continue;
            }
            let lk = if port.kind.is_ferry() {
                LandingKind::Terminal
            } else if port.kind.is_marina() {
                LandingKind::Marina
            } else {
                LandingKind::Quay
            };
            let name = self.buildings.get(b).map_or_else(|| port.kind.label().to_string(), |x| x.name.clone());
            out.push(Landing { kind: lk, at, shore: port.pier[0], name, ashore: port.pier[0].distance(port.pier[1]) + gate.distance(p) * ASHORE_DETOUR, building: Some(b) });
        }
        // Jetties and piers off lots.
        for (b, j) in &self.shore.jetties {
            if j.root.distance(p) > LAND_REACH {
                continue;
            }
            let at = j.tip + j.seaward * (beam * 0.5 + 3.0);
            if !self.boat_room(at, kind) {
                continue;
            }
            let name = self.buildings.get(*b).map_or_else(|| "a jetty".to_string(), |x| format!("{}'s jetty", x.name));
            out.push(Landing { kind: LandingKind::Jetty, at, shore: j.root, name, ashore: j.root.distance(j.tip) + j.root.distance(p) * ASHORE_DETOUR, building: Some(*b) });
        }
        out.sort_by(|a, b| a.ashore.total_cmp(&b.ashore).then(a.name.cmp(&b.name)));
        out.truncate(3);
        out
    }

    /// The landings for incident `id`, for a boat of `kind`.
    fn incident_landings(&self, inc: &crate::services::Incident, kind: BoatKind) -> Vec<Landing> {
        if let Some(bt) = inc.afloat {
            // Alongside the burning boat: a fireboat only.
            if kind != BoatKind::Fireboat {
                return Vec::new();
            }
            let Some(boat) = self.boats.boats.get(bt) else { return Vec::new() };
            let (p, d) = boat.pose(1.0);
            let side = Vec2::new(-d.y, d.x);
            let (_, beam) = boat.kind.size();
            let (_, fb) = kind.size();
            for s in [1.0f32, -1.0] {
                let at = p + side * s * (beam * 0.5 + fb * 0.5 + 4.0);
                if self.landscape.is_water(at) {
                    return vec![Landing { kind: LandingKind::Alongside, at, shore: p, name: format!("alongside the {} {}", boat.kind.label(), boat.name), ashore: 0.0, building: None }];
                }
            }
            return Vec::new();
        }
        let fire = (inc.kind == IncidentKind::Fire && !inc.on_road).then_some(inc.building);
        self.landings_near(inc.pos, kind, fire)
    }

    /// [r18-eboats] The quickest ready boat for incident `id`: its landing,
    /// the way there and the minutes until its crew is at the call (or the
    /// fireboat at work). `beat`: only offers quicker than this.
    pub fn boat_offer(&self, id: u32, beat: Option<f32>) -> Option<BoatOffer> {
        if !self.config.emergency_boats {
            return None;
        }
        let inc = self.services.incident(id)?;
        let kind = BoatKind::for_incident(inc.kind);
        let mut ready: Vec<(f32, BoatId)> = self.boats.boats.iter().filter(|(_, b)| b.kind == kind && self.boat_ready(b)).map(|(id, b)| (b.berth.distance(inc.pos), id)).collect();
        if ready.is_empty() {
            return None;
        }
        ready.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        ready.truncate(3);
        let landings = self.incident_landings(inc, kind);
        let mut best: Option<BoatOffer> = None;
        for (_, bid) in ready {
            let b = &self.boats.boats[bid];
            let exit = self.boat_exit(b);
            let Some(&from) = exit.last() else { continue };
            let exit_len = crate::geom::path_length(&exit);
            for l in &landings {
                // Never quicker than the straight line: skip the routing.
                let floor = SCRAMBLE + self.boat_sail_minutes(kind, exit_len + from.distance(l.at)) + self.ashore_minutes(l.ashore);
                let bar = best.as_ref().map_or(f32::INFINITY, |o| o.minutes).min(beat.unwrap_or(f32::INFINITY));
                if floor >= bar {
                    continue;
                }
                let Some(route) = self.landscape.water_route(from, Some(l.at)) else { continue };
                let mut way = vec![from];
                way.extend(route.into_iter().skip(1));
                if way.last().is_some_and(|q| q.distance(l.at) > 1.0) {
                    way.push(l.at);
                }
                // The river router starts at the nearest node of the
                // centreline, which may lie behind: pulled taut, it runs
                // straight where the water is clear.
                let mut path = exit.clone();
                path.extend(self.taut(&way).into_iter().skip(1));
                path.dedup_by(|a, b| a.distance(*b) < 0.5);
                let metres = crate::geom::path_length(&path);
                if path.len() < 2 || metres > 15_000.0 {
                    continue;
                }
                let minutes = SCRAMBLE + self.boat_sail_minutes(kind, metres) + self.ashore_minutes(l.ashore);
                if minutes < bar {
                    best = Some(BoatOffer { boat: bid, landing: l.clone(), path, minutes });
                }
            }
        }
        best
    }

    /// The water between `a` and `b` is clear the whole way (every 4 m).
    pub(in crate::world) fn clear_water(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / 4.0).ceil().max(1.0) as usize;
        (0..=n).all(|i| self.landscape.is_water(a.lerp(b, i as f32 / n as f32)))
    }

    /// A way over the water pulled taut: from each corner straight on to
    /// the furthest point still in clear water.
    pub(in crate::world) fn taut(&self, pts: &[Vec2]) -> Vec<Vec2> {
        if pts.len() < 3 {
            return pts.to_vec();
        }
        let mut out = vec![pts[0]];
        let mut i = 0;
        while i + 1 < pts.len() {
            let mut j = pts.len() - 1;
            while j > i + 1 && !self.clear_water(pts[i], pts[j]) {
                j -= 1;
            }
            out.push(pts[j]);
            i = j;
        }
        out
    }

    /// [r18-eboats] Minutes the quickest free unit of the kind would take
    /// to `to` by road (or across on a car ferry), as the dispatcher
    /// reckons it: the route at the lanes' limits. None when no free unit
    /// has a way.
    pub(in crate::world) fn road_offer(&self, id: u32, to: (SegmentId, Vec2)) -> Option<(f32, Via)> {
        let inc = self.services.incident(id)?;
        let uk = inc.kind.unit();
        let out = self.units_out();
        let mut free: Vec<(f32, UnitId)> = self.services.units.iter().filter(|(_, u)| u.kind == uk && self.unit_available(u, &out)).map(|(uid, u)| (u.car.and_then(|c| self.traffic.cars.get(c)).map_or(u.pos, |c| c.pos).distance(inc.pos), uid)).collect();
        free.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        free.truncate(3);
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        let net = &self.traffic.net;
        let drive = |lanes: &[crate::traffic::LaneId]| -> f32 { lanes.iter().map(|l| &net.lanes[*l as usize]).map(|l| l.length / (l.speed_limit.max(3.0) * SIREN_SHARE)).sum::<f32>() / tps };
        let mut best: Option<(f32, Via)> = None;
        let mut no_road: Vec<(SegmentId, Vec2)> = Vec::new();
        for (_, uid) in &free {
            let u = &self.services.units[*uid];
            let here = u.car.and_then(|c| self.traffic.cars.get(c)).map_or(u.pos, |c| c.pos);
            let from = if u.state == UnitState::Idle { self.building_lot(u.station).and_then(|l| self.lot_access(l)) } else { self.roads.nearest_street(here).map(|(s, _, _)| (s, here)) };
            let Some(from) = from else { continue };
            let turnout = if u.state == UnitState::Idle { 1.0 } else { 0.0 };
            match self.siren_route(from, to) {
                Some((lanes, _, _)) => {
                    let m = turnout + drive(&lanes);
                    if best.is_none_or(|b| m < b.0) {
                        best = Some((m, Via::Road));
                    }
                }
                None => no_road.push(from),
            }
        }
        if best.is_none() {
            // Across on a car ferry: to the ramp, the lanes, the boat (which
            // may have to come over first), the sailing, on to the call.
            if let Some(from) = no_road.first() {
                if let Some((lanes, _, _, x, y)) = self.unit_ferry_route(*from, to) {
                    let metres = self.ports.links.iter().find(|l| (l.a == x && l.b == y) || (l.a == y && l.b == x)).map_or(600.0, |l| l.metres);
                    let sail = metres / self.config.metres_per_tick(crate::ports::FERRY_SPEED).max(0.01) + crate::ports::FERRY_DWELL as f32 * 0.5;
                    let on = self.building_entrance(y).map_or(0.0, |e| e.distance(inc.pos) * 1.3 / (SIREN_MPS * tps));
                    best = Some((1.0 + drive(&lanes) + 4.0 + sail * 1.5 + on, Via::Ferry));
                }
            }
        }
        best
    }

    /// [r18-eboats] Send boat `o.boat` to incident `id`: its own call, or
    /// (`support`) to help at a fire another unit has.
    pub(in crate::world) fn send_boat(&mut self, id: u32, o: BoatOffer, road: Option<(f32, Via)>, support: bool) {
        let tick = self.clock.tick;
        let Some(b) = self.boats.boats.get_mut(o.boat) else { return };
        let (kind, station) = (b.kind, b.dock);
        // Two boats at one landing lie side by side, not on top of each other.
        let mut path = o.path;
        if let Some(slot) = kind.slot().filter(|k| *k > 0) {
            if let Some(end) = path.last().copied() {
                let out = (end - o.landing.shore).normalize_or(Vec2::X);
                let side = Vec2::new(-out.y, out.x) * if slot == 1 { 8.0 } else { -8.0 };
                if self.landscape.is_water(end + side) && self.landscape.is_water(end + side * 1.5) {
                    path.push(end + side);
                }
            }
        }
        let b = self.boats.boats.get_mut(o.boat).expect("looked up above");
        b.trip = Some(Trip { purpose: crate::boats::Purpose::Call, to: o.landing.name.clone(), place: o.landing.building, path, s: 0.0, prev_s: 0.0, leg: Leg::Out, stay: 0, started: tick, turn_by: u64::MAX });
        b.trips += 1;
        b.duty = Some(Duty {
            incident: id,
            phase: DutyPhase::Sailing,
            landing: o.landing.clone(),
            sent: tick,
            eta: tick + o.minutes.ceil() as u64,
            road_minutes: road.map(|r| r.0),
            road_way: road.map_or_else(|| "no way by road".to_string(), |r| r.1.label().to_string()),
            until: 0,
            patient: None,
            support,
        });
        let sname = self.buildings.get(station).map(|b| b.name.clone()).unwrap_or_default();
        let call = format!("{} 1, {sname}", kind.call_sign());
        let (title, place, dispatcher) = {
            let Some(i) = self.services.incident_mut(id) else { return };
            i.boat = Some(o.boat);
            if !support {
                i.stage = Stage::Dispatched;
                i.dispatched = Some(tick);
                i.unit = None;
                i.via = Via::Boat;
                i.unit_name = Some(call.clone());
            }
            (i.title(), i.place.clone(), i.dispatcher)
        };
        if let Some(d) = dispatcher.and_then(|d| self.citizens.get_mut(d)) {
            let why = match road {
                Some((m, via)) => format!("quicker than {m:.0} min {}", via.label()),
                None => "no way there by road".to_string(),
            };
            d.remember(tick, format!("{title} at {place}: sent {call} by water to {} ({why}).", o.landing.name));
        }
        let st = &mut self.services.stats;
        if support {
            st.fireboat_support_today += 1;
        } else {
            st.boat_calls_today += 1;
            self.events.push(SimEvent::UnitDispatched(id));
        }
    }

    /// [r18-eboats] The dispatcher's choice for incident `id` with the
    /// road access `to`: the boat when it beats every free unit by road (or
    /// car ferry) by `BOAT_EDGE` minutes. True when a boat went.
    pub(in crate::world) fn dispatch_by_water(&mut self, id: u32, to: Option<(SegmentId, Vec2)>) -> bool {
        if !self.config.emergency_boats || self.boats.boats.is_empty() {
            return false;
        }
        let Some(inc) = self.services.incident(id) else { return false };
        let kind = BoatKind::for_incident(inc.kind);
        if !self.boats.boats.values().any(|b| b.kind == kind && self.boat_ready(b)) {
            return false;
        }
        let road = to.and_then(|to| self.road_offer(id, to));
        let beat = road.map(|r| r.0 - BOAT_EDGE);
        if beat.is_some_and(|b| b <= 0.0) {
            return false;
        }
        let Some(offer) = self.boat_offer(id, beat) else { return false };
        // Every unit of the kind out, or none with a way there.
        let uk = BoatKind::for_incident(kind_of(self, id)).slot().map(|k| self.free_units()[k]).unwrap_or(0);
        self.send_boat(id, offer, road, false);
        if road.is_none() {
            let why = if uk == 0 { "every unit by road busy" } else { "no way by road or car ferry" };
            if let Some(d) = self.services.incident(id).and_then(|i| i.boat).and_then(|b| self.boats.boats.get_mut(b)).and_then(|b| b.duty.as_mut()) {
                d.road_way = why.to_string();
            }
        }
        true
    }

    /// [r18-eboats] A burning boat out on the water: no road goes there.
    pub(in crate::world) fn afloat_out(&self, inc: &crate::services::Incident) -> bool {
        inc.afloat.is_some_and(|b| self.boats.boats.get(b).is_none_or(|x| x.trip.is_some()))
    }

    /// [r18-eboats] Is an emergency boat on incident `id` (its own call or
    /// helping)?
    pub(in crate::world) fn boat_on(&self, inc: &crate::services::Incident) -> bool {
        inc.boat.and_then(|b| self.boats.boats.get(b)).is_some_and(|b| b.duty.as_ref().is_some_and(|d| d.incident == inc.id))
    }

    /// [r18-eboats] Engines' worth of fireboats working fire `id`.
    pub fn fireboats_on_scene(&self, id: u32) -> f32 {
        self.boats
            .boats
            .values()
            .filter(|b| b.kind == BoatKind::Fireboat)
            .filter_map(|b| b.duty.as_ref())
            .filter(|d| d.incident == id)
            .map(|d| match d.phase {
                DutyPhase::Fighting => FIREBOAT_POWER,
                DutyPhase::OnScene => FIREBOAT_ASHORE_POWER,
                _ => 0.0,
            })
            .sum()
    }

    // ── under way ──────────────────────────────────────────────────────────

    /// [r18-eboats] Every tick: the emergency boats out moved, their crews
    /// ashore and back, calls answered; every five minutes a fireboat joins
    /// a waterfront fire an engine has; hourly, the islands' cover.
    pub(in crate::world) fn step_station_boats(&mut self) {
        let tick = self.clock.tick;
        if tick % 60 == 37 || (self.boats.island_cover_at.is_none() && !self.connectivity.islands.is_empty()) {
            self.boats.island_cover = self.island_cover();
            self.boats.island_cover_at = Some(tick);
        }
        if self.boats.boats.is_empty() {
            return;
        }
        let ids: Vec<BoatId> = self.boats.boats.iter().filter(|(_, b)| b.mooring == Mooring::Station && b.trip.is_some()).map(|(id, _)| id).collect();
        let tps = self.config.traffic_seconds_per_tick;
        for id in ids {
            self.step_station_boat(id, tick, tps);
        }
        if tick % 5 == 4 && self.config.emergency_boats {
            self.fireboat_support();
        }
    }

    fn step_station_boat(&mut self, id: BoatId, tick: u64, tps: f32) {
        // Moving.
        let (arrived, home) = {
            let b = &mut self.boats.boats[id];
            let kind = b.kind;
            let Some(t) = b.trip.as_mut() else { return };
            t.prev_s = t.s;
            let len = t.length();
            let slow = t.s < BERTH_ZONE || (t.leg == Leg::Out && len - t.s < BERTH_ZONE * 0.5);
            let v = if slow { BERTH_MPS } else { kind.cruise_mps() } * tps;
            match t.leg {
                Leg::Out => {
                    t.s = (t.s + v).min(len);
                    let at = t.s >= len - 1e-3;
                    if at {
                        t.leg = Leg::Stay;
                    }
                    (at, false)
                }
                Leg::Stay => (false, false),
                Leg::Back => {
                    t.s = (t.s - v).max(0.0);
                    (false, t.s <= 0.0)
                }
            }
        };
        let Some(duty) = self.boats.boats[id].duty.clone() else {
            if home {
                let b = &mut self.boats.boats[id];
                b.trip = None;
                b.last_home = tick;
            } else if self.boats.boats[id].trip.as_ref().is_some_and(|t| t.leg != Leg::Back) {
                self.boat_head_home(id);
            }
            return;
        };
        if home {
            self.boat_home(id, duty);
            return;
        }
        let inc = self.services.incident(duty.incident).cloned();
        let live = inc.as_ref().is_some_and(|i| i.active() && i.boat == Some(id));
        if !live && !matches!(duty.phase, DutyPhase::Rejoining | DutyPhase::Returning) {
            match duty.phase {
                DutyPhase::Ashore | DutyPhase::OnScene => self.crew_rejoins(id, false),
                _ => self.boat_head_home(id),
            }
            return;
        }
        match duty.phase {
            DutyPhase::Sailing if arrived => {
                let fights = duty.landing.ashore <= 0.0;
                let ashore = self.ashore_minutes(duty.landing.ashore).ceil() as u64;
                let d = self.boats.boats[id].duty.as_mut().expect("on a call");
                if fights {
                    d.phase = DutyPhase::Fighting;
                    if inc.as_ref().is_some_and(|i| i.stage == Stage::Dispatched) {
                        // [RS11] A support fireboat there before the engine:
                        // the call was answered by water, not by road.
                        if duty.support {
                            if let Some(i) = self.services.incident_mut(duty.incident) {
                                i.via = Via::Boat;
                            }
                        }
                        self.on_scene(duty.incident);
                    }
                } else {
                    d.phase = DutyPhase::Ashore;
                    d.until = tick + ashore;
                }
            }
            DutyPhase::Ashore if tick >= duty.until => {
                let d = self.boats.boats[id].duty.as_mut().expect("on a call");
                d.phase = DutyPhase::OnScene;
                if inc.as_ref().is_some_and(|i| i.stage == Stage::Dispatched) {
                    if duty.support {
                        if let Some(i) = self.services.incident_mut(duty.incident) {
                            i.via = Via::Boat;
                        }
                    }
                    self.on_scene(duty.incident);
                }
            }
            DutyPhase::Rejoining if tick >= duty.until => {
                if let Some(d) = self.boats.boats[id].duty.as_mut() {
                    d.phase = DutyPhase::Returning;
                }
                self.boat_turn_back(id);
            }
            _ => {}
        }
    }

    /// Back the way it came.
    fn boat_turn_back(&mut self, id: BoatId) {
        if let Some(t) = self.boats.boats.get_mut(id).and_then(|b| b.trip.as_mut()) {
            t.leg = Leg::Back;
            t.prev_s = t.s;
        }
    }

    /// Done (or called off): the crew back aboard, home.
    fn boat_head_home(&mut self, id: BoatId) {
        if let Some(d) = self.boats.boats.get_mut(id).and_then(|b| b.duty.as_mut()) {
            d.phase = DutyPhase::Returning;
        }
        self.boat_turn_back(id);
    }

    /// The crew walk back to the boat from the call (`carrying`: with
    /// the patient on the stretcher, slower).
    fn crew_rejoins(&mut self, id: BoatId, carrying: bool) {
        let tick = self.clock.tick;
        let Some(ashore) = self.boats.boats.get(id).and_then(|b| b.duty.as_ref()).map(|d| d.landing.ashore) else { return };
        let m = self.ashore_minutes(ashore) * if carrying { 1.5 } else { 1.0 };
        if let Some(d) = self.boats.boats.get_mut(id).and_then(|b| b.duty.as_mut()) {
            d.phase = DutyPhase::Rejoining;
            d.until = tick + m.ceil() as u64;
        }
    }

    /// [r18-eboats] The water ambulance's crew have treated the patient of
    /// incident `id`: aboard, and back to its hospital. False when no water
    /// ambulance has the call.
    pub(in crate::world) fn boat_takes_patient(&mut self, id: u32) -> bool {
        let Some(inc) = self.services.incident(id).cloned() else { return false };
        let Some(bid) = inc.boat.filter(|b| self.boats.boats.get(*b).is_some_and(|x| x.kind == BoatKind::WaterAmbulance && x.duty.as_ref().is_some_and(|d| d.incident == id))) else { return false };
        let Some(p) = inc.citizen.filter(|c| self.citizens.contains_key(*c)) else { return false };
        // A bed at its own hospital, else the nearest with one.
        let station = self.boats.boats[bid].dock;
        let beds = |w: &World, h: BuildingId| w.buildings.get(h).and_then(|b| b.service).is_some_and(|s| s.kind == ServiceKind::Health && (w.services.admissions.iter().filter(|a| a.hospital == h).count() as u32) < s.kind.capacity(s.tier));
        if !beds(self, station) && self.hospital_with_bed(inc.pos).is_none() {
            return false;
        }
        if let Some(d) = self.boats.boats[bid].duty.as_mut() {
            d.patient = Some(p);
        }
        self.crew_rejoins(bid, true);
        if let Some(i) = self.services.incident_mut(id) {
            i.stage = Stage::Transporting;
        }
        let tick = self.clock.tick;
        if let Some(c) = self.citizens.get_mut(p) {
            c.thought = "On a stretcher, down to a boat. A boat?".to_string();
            c.remember(tick, "The paramedics came by boat and carried me down to it.");
        }
        true
    }

    /// Home at the berth: a patient aboard goes to a bed.
    fn boat_home(&mut self, id: BoatId, duty: Duty) {
        let tick = self.clock.tick;
        let station = self.boats.boats[id].dock;
        {
            let b = &mut self.boats.boats[id];
            b.trip = None;
            b.duty = None;
            b.last_home = tick;
        }
        let Some(p) = duty.patient else { return };
        let live = self.services.incident(duty.incident).is_some_and(|i| i.active() && i.stage == Stage::Transporting);
        if !live {
            return;
        }
        let beds = |w: &World, h: BuildingId| w.buildings.get(h).and_then(|b| b.service).is_some_and(|s| s.kind == ServiceKind::Health && (w.services.admissions.iter().filter(|a| a.hospital == h).count() as u32) < s.kind.capacity(s.tier));
        let berth = self.boats.boats[id].berth;
        let h = if beds(self, station) { Some(station) } else { self.hospital_with_bed(berth) };
        match h {
            Some(h) if self.citizens.contains_key(p) => {
                self.admit(duty.incident, p, h);
                if let Some(c) = self.citizens.get_mut(p) {
                    c.remember(tick, "Taken to hospital by water ambulance. Never been so glad to see a pier.");
                }
            }
            _ => self.treat_on_site(duty.incident),
        }
    }

    /// Every five minutes: a ready fireboat joins a waterfront fire an
    /// engine has (or is on its way to), if it can work it from the water
    /// and be there soon.
    fn fireboat_support(&mut self) {
        let fires: Vec<u32> = self
            .services
            .active()
            .filter(|i| i.kind == IncidentKind::Fire && i.afloat.is_none() && !i.outside && i.boat.is_none() && i.intensity >= SUPPORT_INTENSITY && matches!(i.stage, Stage::Dispatched | Stage::OnScene))
            .map(|i| i.id)
            .collect();
        for id in fires {
            if !self.boats.boats.values().any(|b| b.kind == BoatKind::Fireboat && self.boat_ready(b)) {
                return;
            }
            let Some(o) = self.boat_offer(id, Some(SUPPORT_MAX)) else { continue };
            if o.landing.kind != LandingKind::OffBuilding {
                continue;
            }
            self.send_boat(id, o, None, true);
        }
    }

    // ── fires aboard ───────────────────────────────────────────────────────

    /// [r18-eboats] Hourly: a resident's boat may catch fire (a hash of
    /// the boat and the hour).
    pub(in crate::world) fn roll_boat_fires(&mut self) {
        if !self.config.emergency_boats || self.boats.boats.is_empty() {
            return;
        }
        let hour = self.clock.tick / 60;
        let burning: Vec<BoatId> = self.services.active().filter_map(|i| i.afloat).collect();
        let catch: Vec<BoatId> = self
            .boats
            .boats
            .iter()
            .filter(|(id, b)| b.mooring != Mooring::Station && !burning.contains(id) && self.buildings.contains_key(b.dock))
            .filter(|(_, b)| {
                let p = BOAT_FIRE_RISK * if b.trip.is_some() { 2.0 } else { 1.0 };
                (crate::hash::mix2(b.seed ^ 0xF1AE, hour) % 1_000_000) as f32 / 1_000_000.0 < p
            })
            .map(|(id, _)| id)
            .collect();
        for id in catch {
            self.start_boat_fire(id);
        }
    }

    /// [r18-eboats] Set boat `id` alight where it is. Returns the incident.
    pub fn start_boat_fire(&mut self, id: BoatId) -> Option<u32> {
        let b = self.boats.boats.get(id)?;
        if b.mooring == Mooring::Station || self.services.active().any(|i| i.afloat == Some(id)) || !self.buildings.contains_key(b.dock) {
            return None;
        }
        let (pos, _) = b.pose(1.0);
        let (dock, owner, label) = (b.dock, b.owner, format!("the {} {}", b.kind.label(), b.name));
        // Somebody sees the smoke within a few minutes.
        let delay = 2 + crate::hash::mix2(b.seed, self.clock.tick) % 6;
        let iid = self.open_incident(IncidentKind::Fire, dock, None, None, delay);
        if let Some(i) = self.services.incident_mut(iid) {
            i.afloat = Some(id);
            i.pos = pos;
            i.place = label.clone();
        }
        self.services.stats.boat_fires_today += 1;
        let tick = self.clock.tick;
        let members: Vec<CitizenId> = self.households.get(owner).map(|h| h.members.clone()).unwrap_or_default();
        for m in members {
            if let Some(c) = self.citizens.get_mut(m) {
                c.remember(tick, format!("Our boat caught fire: {label}."));
                c.mood = (c.mood - 0.08).max(0.0);
            }
        }
        Some(iid)
    }

    /// [r18-eboats] One tick of a fire aboard a boat: it grows, or the
    /// fireboat (or an engine on the quay, at the berth) knocks it down;
    /// burned out, the boat is lost. True when the incident ended.
    pub(in crate::world) fn step_boat_fire(&mut self, id: u32, boat: BoatId) -> bool {
        if !self.boats.boats.contains_key(boat) {
            self.resolve(id, crate::services::Outcome::Gone);
            return true;
        }
        let power = self.engines_on_scene(id) as f32 + self.fireboats_on_scene(id);
        let (intensity, fighting) = {
            let Some(i) = self.services.incident_mut(id) else { return true };
            let fighting = i.stage == Stage::OnScene && power > 0.0;
            if fighting {
                i.intensity -= crate::services::ENGINE_RATE * power;
            } else {
                i.intensity = (i.intensity + BOAT_FIRE_GROWTH).min(1.0);
            }
            if let Some(b) = self.boats.boats.get(boat) {
                i.pos = b.pose(1.0).0;
            }
            (i.intensity, fighting)
        };
        if intensity <= 0.0 {
            if let Some(i) = self.services.incident_mut(id) {
                i.intensity = 0.0;
            }
            self.resolve(id, crate::services::Outcome::Extinguished);
            // Out: it limps home.
            if let Some(t) = self.boats.boats.get_mut(boat).and_then(|b| b.trip.as_mut()) {
                if t.leg != Leg::Back {
                    t.leg = Leg::Back;
                    t.prev_s = t.s;
                }
            }
            return true;
        }
        if intensity >= 1.0 && !fighting {
            let tick = self.clock.tick;
            let (owner, label) = self.boats.boats.get(boat).map_or((HouseholdId::default(), String::new()), |b| (b.owner, format!("the {} {}", b.kind.label(), b.name)));
            for m in self.households.get(owner).map(|h| h.members.clone()).unwrap_or_default() {
                if let Some(c) = self.citizens.get_mut(m) {
                    c.remember(tick, format!("We lost {label} to the fire. Burned to the waterline."));
                    c.mood = (c.mood - 0.12).max(0.0);
                }
            }
            self.boats.boats.remove(boat);
            self.services.stats.boats_burned_total += 1;
            self.resolve(id, crate::services::Outcome::BurnedDown);
            return true;
        }
        false
    }

    // ── the islands ────────────────────────────────────────────────────────

    /// [r18-eboats] Each island's quickest reach for fire, police and an
    /// ambulance: a crewed station on the island, a unit across on the car
    /// ferry, or a boat (ready or not: its usual reach).
    pub fn island_cover(&self) -> Vec<IslandCover> {
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        let m = self.clock.minute_of_day() as u32;
        let mut out = Vec::new();
        for (k, isl) in self.connectivity.islands.iter().enumerate() {
            let center = isl.center;
            let name = isl.terminals.first().and_then(|t| self.buildings.get(*t)).map_or_else(|| "An island".to_string(), |b| format!("The island by {}", b.name));
            let mut best: [Option<(f32, Via)>; 3] = [None; 3];
            let mut take = |slot: usize, minutes: f32, via: Via| {
                if best[slot].is_none_or(|b| minutes < b.0) {
                    best[slot] = Some((minutes, via));
                }
            };
            for (slot, sk) in [(0, ServiceKind::Fire), (1, ServiceKind::Police), (2, ServiceKind::Health)] {
                let uk = match slot {
                    0 => UnitKind::FireEngine,
                    1 => UnitKind::PoliceCar,
                    _ => UnitKind::Ambulance,
                };
                let stations: Vec<(BuildingId, Vec2, bool)> = self
                    .buildings
                    .iter()
                    .filter(|(id, b)| b.service.is_some_and(|s| s.kind == sk) && self.crewed_units(*id) > 0 && self.services.units.values().any(|u| u.station == *id && u.kind == uk))
                    .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, l.center, self.island_of(id) == Some(k))))
                    .collect();
                for (_, at, here) in &stations {
                    if *here {
                        take(slot, 1.0 + at.distance(center) * 1.3 / (SIREN_MPS * tps), Via::Road);
                    }
                }
                // Across on the car ferry, from the nearest station on the
                // mainland to a mainland terminal.
                if isl.car_ferry {
                    if let Some((sail, _)) = self.island_crossing(k, m) {
                        let gate = isl.mainland.iter().filter_map(|t| self.building_entrance(*t)).next();
                        let arrive = isl.terminals.iter().filter_map(|t| self.building_entrance(*t)).map(|e| e.distance(center)).fold(f32::INFINITY, f32::min);
                        if let Some(g) = gate {
                            let near = stations.iter().filter(|s| !s.2).map(|s| s.1.distance(g)).fold(f32::INFINITY, f32::min);
                            if near.is_finite() && arrive.is_finite() {
                                take(slot, 1.0 + near * 1.3 / (SIREN_MPS * tps) + 4.0 + sail * 1.5 + arrive * 1.3 / (SIREN_MPS * tps), Via::Ferry);
                            }
                        }
                    }
                }
                // A boat.
                let kind = [BoatKind::Fireboat, BoatKind::PoliceBoat, BoatKind::WaterAmbulance][slot];
                let landings = self.landings_near(center, kind, None);
                if landings.is_empty() {
                    continue;
                }
                for b in self.boats.boats.values().filter(|b| b.kind == kind && b.mooring == Mooring::Station && self.boat_crewed(b.dock)) {
                    let exit = self.boat_exit(b);
                    let Some(&from) = exit.last() else { continue };
                    let exit_len = crate::geom::path_length(&exit);
                    for l in &landings {
                        let Some(route) = self.landscape.water_route(from, Some(l.at)) else { continue };
                        let metres = exit_len + crate::geom::path_length(&self.taut(&route));
                        take(slot, SCRAMBLE + self.boat_sail_minutes(kind, metres) + self.ashore_minutes(l.ashore), Via::Boat);
                    }
                }
            }
            out.push(IslandCover { island: k, name, center, residents: isl.residents, buildings: isl.buildings.len() as u32, best });
        }
        out
    }
}
