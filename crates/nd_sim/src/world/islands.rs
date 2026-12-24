//! [ferry-islands] Islands reached only by ferry.
//!
//! A part of the city with no road or path to the rest (an island, a spit
//! across a bay) is not stranded when one of its ferry terminals has boats
//! to a terminal on the main network: it is an **island** (`Island`, worked
//! out with the stranded areas in `refresh_connectivity`). Then:
//!
//! - **Ferries are a trip mode** (`TripMode::Ferry`, `TransitLeg::Ferry`):
//!   a resident going between two walk networks walks to the terminal,
//!   waits on the pier, boards the next boat that sails for the other
//!   terminal (one from either end: a boat from the far terminal calls
//!   here and sails back), rides out of sight, steps off and goes on as
//!   after any ride. The planner weighs the walk, the wait (by both
//!   terminals' timetables, `ferry_wait`) and the sailing. Out of hours
//!   the wait is until the first boat of the morning: the last boat home
//!   matters, and a rider who missed it waits on the pier all night.
//! - **Freight crosses by water** (`queue_ferry_load`): a load for an
//!   island with no road from the city waits at the mainland terminal; a
//!   car ferry drives the lorry aboard and it drives off on the island
//!   (`LORRY_LANES` of its deck, up to a quarter of it), a passenger boat
//!   takes `HOLD_LOADS` pallets in its hold and porters carry them on.
//!   Building sites there build (`island_supplied`).
//! - **Island life is a choice**: a household offered an island home
//!   takes it by its liking for quiet, how its earners would get to work
//!   and whether the boats run when their shifts end (`island_appeal`);
//!   the land has its own price (quiet and views, less the crossing:
//!   `splat_islands`); islanders out of work look for work on the island
//!   first; earners worn down by the crossing move to the mainland
//!   (`island_move`).
//!
//! Nothing here draws from the world's stream: choices are hashes of the
//! household, the day and the place.

use super::*;
use crate::hash::{mix, unit};
use crate::ports::{self, FerryLink, FerryLoad, PortKind, ShipKind};
use crate::world::connectivity::Island;
use crate::world::trips::{ModeOption, ModePlan, TripQuery};
use crate::citizens::{LifeStage, TripMode};
use slotmap::Key;

/// [r25-flags] How far in from the pier's edge (its bollards stand half a
/// metre in) the nearest waiting rider stands, metres.
pub(in crate::world) const PIER_EDGE_CLEAR: f32 = 1.0;

/// [ferry-islands] Longest a rider waits on the pier before giving up
/// (they wait out the night for the first boat).
pub const FERRY_GIVE_UP: u64 = 14 * 60;
/// [ferry-islands] Least and most the planner expects to wait for a boat
/// while they sail.
pub const MIN_FERRY_WAIT: f32 = 4.0;
pub const MAX_FERRY_WAIT: f32 = 120.0;
/// [ferry-islands] Ferry minutes against what a trip "should" take before
/// it hurts: islanders know the crossing takes its time.
pub const FERRY_GRACE: f32 = 40.0;
/// [ferry-islands] The land value of an island: the quiet and the views,
/// and what each minute of the crossing (wait and sail) beyond
/// `CALM_MINUTES` takes off.
pub const ISLAND_CALM: f32 = 0.08;
pub const CALM_MINUTES: f32 = 20.0;
pub const PER_FERRY_MINUTE: f32 = 0.004;
/// [ferry-islands] Pain of the ferry (bad half-hours, remembered) past
/// which an islander's household thinks of moving to the mainland, and
/// the chance a day that it does.
pub const FERRY_MOVE_PAIN: f32 = 1.6;
const FERRY_MOVE_CHANCE: f32 = 0.25;

/// [ferry-islands] Residents waiting on the piers for one crossing (both
/// ways counted) that bring the next boat from either end there instead of
/// its turn.
pub const CALL_DEMAND: u32 = 8;
/// [ferry-islands] Minutes before the boats stop that islanders out on the
/// mainland set off for the pier.
pub const LAST_BOAT_LEAD: u32 = 120;
/// [ferry-islands] Farther than this from the pier, a rider gets to the
/// terminal as a trip of its own (a bus, the car) before walking out on it.
pub const PIER_WALK: f32 = 350.0;
/// [ferry-islands] Residents on the piers for one crossing (both ways) that
/// bring an extra sailing, and the least gap between sailings then.
pub const EXTRA_SAILING_CROWD: u32 = 40;
pub const EXTRA_SAILING_GAP: u64 = 25;
/// [ferry-islands] Minutes before the boats stop when a terminal sweeps up
/// whoever is left on the piers (a boat for a single rider).
pub const LAST_SWEEP: u32 = 45;
/// [ferry-islands] Why a trip across the water found no way: the boats.
pub const NO_FERRY: &str = "no ferry is running across now";
/// [r18-ferries] A walk network with a pavement or path this near a
/// terminal's gate (on dry land) is served by it: across its forecourt.
pub const SERVE_REACH: f32 = 90.0;

/// [ferry-islands] A crossing as the planner sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerryPlan {
    pub board: BuildingId,
    pub alight: BuildingId,
    /// Where to wait on `board`'s pier, and `alight`'s gate.
    pub stop: Vec2,
    pub exit: Vec2,
    pub wait: f32,
    pub sail: f32,
    /// Minutes to the pier and on from the far one.
    pub ends: f32,
    /// Walking at both ends, metres as the crow flies.
    pub walk: f32,
}

/// [ferry-islands] One island for the panels and the remote API.
#[derive(Clone, Debug, PartialEq)]
pub struct IslandInfo {
    pub center: Vec2,
    pub name: String,
    pub terminals: Vec<BuildingId>,
    pub mainland: Vec<BuildingId>,
    pub car_ferry: bool,
    pub buildings: u32,
    pub residents: u32,
    pub workers: u32,
    /// Shortest sailing to the mainland, and the wait for a boat now.
    pub sail_minutes: f32,
    pub wait_minutes: Option<f32>,
    /// Services with a station on the island (police, fire, health).
    pub police: bool,
    pub fire: bool,
    pub health: bool,
    pub loads_waiting: u32,
}

impl World {
    // ── the links ────────────────────────────────────────────────────────

    /// Every pair of ferry terminals in town a boat can sail between, with
    /// the length of the sailing. Worked out with the port links.
    /// [r42-transit] With them, how long each terminal's longest run keeps a
    /// boat away (`Port::longest_run`).
    pub(in crate::world) fn refresh_ferry_links(&mut self) {
        let terms: Vec<(BuildingId, Vec2, PortKind)> = self.ports.ports.values().filter(|p| p.kind.is_ferry() && p.sails()).filter_map(|p| p.building.map(|b| (b, p.berth, p.kind))).collect();
        let mut pairs = Vec::new();
        let mut ends = Vec::new();
        for i in 0..terms.len() {
            for j in i + 1..terms.len() {
                pairs.push((terms[i].1, Some(terms[j].1)));
                ends.push((i, j));
            }
        }
        let berths: Vec<Vec2> = terms.iter().map(|t| t.1).collect();
        let (routes, outs) = self.landscape.water_routes_batch(&pairs, &berths);
        let mut links = Vec::new();
        for ((i, j), r) in ends.into_iter().zip(routes) {
            let Some(r) = r else { continue };
            let large = |k: PortKind| k.car_deck() > 0;
            links.push(FerryLink { a: terms[i].0, b: terms[j].0, metres: crate::geom::path_length(&r), cars: large(terms[i].2) && large(terms[j].2) });
        }
        self.ports.links = links;
        let speed = self.config.metres_per_tick(ports::FERRY_SPEED).max(0.01);
        for ((b, ..), out) in terms.iter().zip(outs) {
            let across = self.ports.links.iter().filter(|l| l.other(*b).is_some()).map(|l| l.metres / speed).fold(0.0, f32::max);
            let land = &self.landscape;
            let Some(port) = self.ports.ports.values_mut().find(|p| p.building == Some(*b)) else { continue };
            // (Hurried along once out of sight, and unloading at home.)
            let away = out.iter().filter(|(e, _)| port.remote.iter().any(|r| r.edge == *e)).map(|(_, r)| Self::sailing_ticks(land, r, 0.0, speed, true)).fold(0.0, f32::max);
            let to_town = if away > 0.0 { 2.0 * away + ports::FERRY_UNLOAD as f32 } else { 0.0 };
            port.longest_run = to_town.max(2.0 * across) + 2.0 * port.kind.ferry_ship().ferry_dwell() as f32;
        }
    }

    /// [ferry-islands] The links at terminal `b`.
    pub fn ferry_links_at(&self, b: BuildingId) -> Vec<FerryLink> {
        self.ports.links.iter().filter(|l| l.other(b).is_some()).copied().collect()
    }

    /// The walk network (component) at `p`, by the node a walk from there
    /// would start at.
    pub(in crate::world) fn walk_comp_at(&self, p: Vec2) -> Option<u32> {
        self.walk.snap_end(p).and_then(|n| self.walk.component(n))
    }

    /// Minutes a ferry takes over `metres`, with its time alongside.
    pub(in crate::world) fn sail_minutes(&self, metres: f32) -> f32 {
        metres / self.config.metres_per_tick(ports::FERRY_SPEED).max(0.01) + ports::FERRY_DWELL as f32 * 0.5
    }

    /// [ferry-islands] Does terminal `b` serve an island (it stands on one,
    /// or one of the terminals it sails to does)? Such a terminal keeps its
    /// boats for the crossing in the rush hours instead of runs out of town.
    pub(in crate::world) fn island_duty(&self, b: BuildingId) -> bool {
        self.connectivity.islands.iter().any(|i| i.terminals.contains(&b) || i.mainland.contains(&b))
    }

    /// [ferry-islands] Is the sailing number `turn` from `port` (with other
    /// terminals to go to unless `alone`) a run out of town? Turn about,
    /// except that a terminal serving an island sails across in the rush.
    pub(in crate::world) fn remote_turn(&self, port: &crate::ports::Port, alone: bool, turn: usize, minute: u32) -> bool {
        if port.remote.is_empty() {
            return false;
        }
        if alone {
            return true;
        }
        let rush = |(a, b): (u32, u32)| (a..b).contains(&(minute % 1440));
        if (rush(crate::timetable::AM_RUSH) || rush(crate::timetable::PM_RUSH)) && port.building.is_some_and(|b| self.island_duty(b)) {
            return false;
        }
        turn % 2 == 0
    }

    /// [ferry-islands] How many boats an hour sail from terminal `x` for
    /// terminal `y` at minute `m` of the day: `x`'s own for `y` and `y`'s,
    /// which call at `x` on the way back. 0 while neither sails.
    fn boats_per_minute(&self, x: BuildingId, y: BuildingId, m: u32) -> f32 {
        let mut rate = 0.0;
        for (t, other) in [(x, y), (y, x)] {
            let Some(p) = self.ports.port_of(t) else { continue };
            let Some(h) = p.ferry_headway_at(m) else { continue };
            let _ = other;
            let others = self.ports.links.iter().filter(|l| l.other(t).is_some()).count().max(1) as f32;
            // The share of its runs that go to the other end: all but the
            // runs out of town, which take every other turn.
            let share = if self.remote_turn(p, false, 0, m) { 0.5 / others } else { 1.0 / others };
            rate += share / h.max(1) as f32;
        }
        rate
    }

    /// [ferry-islands] Minutes a rider reaching `x`'s pier at minute `m`
    /// of the day would wait for a boat to `y`: half the gap between
    /// boats while they sail; out of hours, until the first boat of the
    /// morning (None when no boat sails within the day).
    pub fn ferry_wait(&self, x: BuildingId, y: BuildingId, m: u32) -> Option<f32> {
        let rate = self.boats_per_minute(x, y, m);
        if rate > 0.0 {
            return Some((0.5 / rate).clamp(MIN_FERRY_WAIT, MAX_FERRY_WAIT));
        }
        // Out of hours: step on to the first boat.
        (1..=24 * 4).map(|k| m + k * 15).find(|&t| self.boats_per_minute(x, y, t) > 0.0).map(|t| (t - m) as f32 + (0.5 / self.boats_per_minute(x, y, t)).clamp(MIN_FERRY_WAIT, MAX_FERRY_WAIT))
    }

    /// [ferry-islands] Residents waiting on the piers, by (board, alight).
    pub fn pier_queues(&self) -> std::collections::BTreeMap<(BuildingId, BuildingId), u32> {
        let mut out = std::collections::BTreeMap::new();
        if self.ports.links.is_empty() {
            return out;
        }
        for c in self.citizens.values() {
            if let (Activity::Waiting { .. }, Some(TransitLeg::Ferry { board, alight })) = (&c.activity, c.transit.map(|t| t.leg)) {
                *out.entry((board, alight)).or_insert(0) += 1;
            }
        }
        out
    }

    /// [r18-ferries] Demand for each crossing (board, alight): residents on
    /// the piers (`pier_queues`) and the vehicles in the lanes for the car
    /// ferry, an emergency unit counting as a full call (`CALL_DEMAND`).
    pub fn ferry_demand(&self) -> std::collections::BTreeMap<(BuildingId, BuildingId), u32> {
        let mut out = self.pier_queues();
        for q in self.ports.car_queue.iter().filter(|q| !q.aboard) {
            *out.entry((q.at, q.to)).or_insert(0) += if q.is_unit() { CALL_DEMAND } else { 1 };
        }
        out
    }

    /// [r18-ferries] An emergency unit in terminal `b`'s lanes, waiting for
    /// the car ferry across.
    pub fn unit_in_lanes(&self, b: BuildingId) -> Option<BuildingId> {
        self.ports.car_queue.iter().find(|q| q.is_unit() && !q.aboard && q.at == b).map(|q| q.to)
    }

    /// [r18-ferries] Terminal `port` (`b`) at minute `minute` with `queues`
    /// waiting: the least gap since its last sailing before the next goes,
    /// and its timetable's headway then (a sailing sooner is an extra one,
    /// paid for: `FERRY_RUN_COST`). A crowded pier (or the last sweep of
    /// the evening) brings `EXTRA_SAILING_GAP`; an emergency unit in the
    /// lanes a boat at once, day or night. None while no boat goes.
    pub(in crate::world) fn sailing_gap(&self, port: &crate::ports::Port, b: BuildingId, minute: u32, queues: &std::collections::BTreeMap<(BuildingId, BuildingId), u32>) -> Option<(u64, u64)> {
        let regular = port.ferry_headway_at(minute);
        // [RS2] Only for a crossing a car ferry can make: a unit waiting
        // for one that no longer runs brought a paid boat every time the
        // pier was free, round the clock.
        if self.unit_in_lanes(b).is_some_and(|t| self.ports.links.iter().any(|l| l.cars && l.other(b) == Some(t))) {
            return Some((0, regular.unwrap_or(u64::MAX)));
        }
        let h = regular?;
        let closing = port.ferry_headway_at((minute + LAST_SWEEP) % 1440).is_none();
        let crowded = queues.iter().any(|(&(x, y), &n)| (x == b || y == b) && (n >= EXTRA_SAILING_CROWD || closing));
        Some((if crowded { h.min(EXTRA_SAILING_GAP) } else { h }, h))
    }

    /// [r18-ferries] Where terminal `b`'s next boat is called instead of its
    /// turn: across for an emergency unit in its lanes first; else the
    /// terminal among `others` with the most waiting for a crossing to or
    /// from here, once `CALL_DEMAND` are (anyone at all for the last
    /// sweep, `closing`) and more than are leaving for the towns off the map.
    pub(in crate::world) fn called_to(&self, b: BuildingId, others: &[BuildingId], queues: &std::collections::BTreeMap<(BuildingId, BuildingId), u32>, closing: bool) -> Option<BuildingId> {
        if let Some(t) = self.unit_in_lanes(b).filter(|t| others.contains(t)) {
            return Some(t);
        }
        if queues.is_empty() {
            return None;
        }
        let leaving = self.ports.boarding.get(&b).copied().unwrap_or(0);
        let demand = |ob: BuildingId| queues.get(&(b, ob)).copied().unwrap_or(0) + queues.get(&(ob, b)).copied().unwrap_or(0);
        let call = if closing { 1 } else { CALL_DEMAND };
        others.iter().copied().filter(|&ob| demand(ob) >= call && demand(ob) > leaving).max_by_key(|&ob| (demand(ob), std::cmp::Reverse(ob)))
    }

    /// [ferry-islands] Where to wait on a terminal's pier: along it, a
    /// little to one side, spread by the rider.
    /// [r25-flags] (PT30-9, Harvey: "these people are waiting in the water
    /// beside the pier instead of on it") The side was read from
    /// `unit(h >> 20)`, and `unit` takes the top 24 bits: of a hash
    /// shifted down by 20 that is 4 bits over 2^24, always about 0. So
    /// everyone stood in one file 0.45 of the width out, on the bollards
    /// of the pier's edge (and, with nothing telling the renderer of the
    /// deck, down at the water: `pier_deck_at`). Now a hash of its own
    /// spreads them over the deck, a metre clear of the edge.
    pub(in crate::world) fn pier_spot(&self, b: BuildingId, who: u64) -> Option<Vec2> {
        let p = self.ports.port_of(b)?;
        let h = mix(who, 0x91E5);
        let t = 0.15 + 0.55 * unit(h);
        let half = (p.kind.pier().1 * 0.5 - PIER_EDGE_CLEAR).max(0.0);
        let side = (unit(mix(who, 0x51DE)) * 2.0 - 1.0) * half;
        Some(p.pier[0].lerp(p.pier[1], t) + p.along * side)
    }

    /// [r25-viewdeck] Riders an older save left waiting this far off a
    /// pier's edge (in the water beside it) are moved onto its deck, m.
    pub(in crate::world) const DECK_REACH: f32 = 6.0;

    /// [r25-flags] Everyone waiting for a ferry stands at their own spot
    /// on the pier's deck (`pier_spot`): after a load, for saves made when
    /// the spots were all on its edge.
    pub(in crate::world) fn riders_onto_the_deck(&mut self) {
        let moved: Vec<(CitizenId, Vec2)> = self
            .citizens
            .iter()
            .filter_map(|(id, c)| {
                let Activity::Waiting { at } = c.activity else { return None };
                let Some(crate::transit::TransitTrip { leg: crate::transit::TransitLeg::Ferry { board, .. }, .. }) = c.transit else { return None };
                let spot = self.pier_spot(board, c.seed)?;
                let port = self.ports.port_of(board)?;
                // Those out on the pier, and (r25-viewdeck fix) those an
                // older save left standing in the water: beside the deck
                // (within `DECK_REACH` of its edge) or anywhere wet. Not a
                // queue held back at the gate on dry land.
                let off_edge = crate::roads::project_on_segment(at, port.pier[0], port.pier[1]).1.distance(at) - port.kind.pier().1 * 0.5;
                let at_gate = self.building_entrance(board).is_some_and(|g| g.distance(at) < 1.0);
                let wet = !self.landscape.is_flat() && self.landscape.is_water(at);
                let stray = wet || (off_edge <= Self::DECK_REACH && !at_gate);
                ((port.on_pier(at) || stray) && at.distance(spot) > 0.05).then_some((id, spot))
            })
            .collect();
        for (id, spot) in moved {
            let c = &mut self.citizens[id];
            c.activity = Activity::Waiting { at: spot };
            c.pos = spot;
        }
    }

    /// [r25-flags] (PT30-9) The deck someone at `p` stands on when `p` is
    /// on a dock's pier (a ferry terminal's, a shipping or fishing port's
    /// quay, a marina's main pontoon): its height, as drawn. None off the
    /// piers, on a pier not yet built, and in a flat city. The renderer
    /// stood everyone on the ground or the water under the deck.
    /// [r25-viewdeck] The higher of the deck and the ground: at the pier's
    /// root the bank can stand above the deck, and walkers there sank into it.
    pub fn pier_deck_at(&self, p: Vec2) -> Option<f32> {
        if !self.relief || self.landscape.is_flat() {
            return None;
        }
        if let Some(port) = self.ports.ports.values().find(|port| !port.site && port.on_pier(p)) {
            return Some(port.deck_height().max(self.ground_height(p)));
        }
        // [r39-people] A pleasure pier's boards (a deck of the built ground).
        self.attractions.piers.values().find(|d| d.contains(p)).map(|_| self.ground.decks_at(p).into_iter().fold(self.ground_height(p), f32::max))
    }

    /// [r25-flags] Does the leg `from`..`to` pass within `reach` of a pier
    /// (whoever walks it may be up on the deck)?
    pub fn leg_near_pier(&self, from: Vec2, to: Vec2, reach: f32) -> bool {
        if !self.relief || self.landscape.is_flat() {
            return false;
        }
        let (lo, hi) = (from.min(to) - Vec2::splat(reach), from.max(to) + Vec2::splat(reach));
        self.ports.ports.values().map(|port| port.pier).chain(self.attractions.piers.values().map(|d| [d.root, d.tip])).any(|[a, b]| {
            let (plo, phi) = (a.min(b), a.max(b));
            plo.x <= hi.x && phi.x >= lo.x && plo.y <= hi.y && phi.y >= lo.y
        })
    }

    /// [ferry-islands] The best crossing from `from` to `to` when they lie
    /// on different walk networks joined by a ferry: board where the walk
    /// there, the wait and the sailing are least. `arrive` gives the
    /// minute of the day a walk of so many metres reaches the pier.
    /// [r18-ferries] Or two crossings, changing boats on a network between
    /// (island to island by way of the mainland, or a boat on to where the
    /// first one does not go): the plan is the first crossing, with the
    /// wait, sailing and walking of both; off the first boat the rider
    /// plans again and takes the second. A terminal serves the walk
    /// networks within `SERVE_REACH` of its gate (`terminal_comps`).
    pub(in crate::world) fn plan_ferry_trip(&self, id: CitizenId, from: Vec2, to: Vec2, arrive: &dyn Fn(f32) -> u32) -> Option<FerryPlan> {
        if self.ports.links.is_empty() {
            return None;
        }
        let cf = self.walk_comp_at(from)?;
        let ct = self.walk_comp_at(to)?;
        if cf == ct {
            return None;
        }
        let _ = arrive;
        let walk = self.config.walk_speed.max(0.1);
        let works = |b: BuildingId| self.ports.port_of(b).is_some_and(|p| p.works());
        // The networks each working terminal on a crossing serves.
        let mut serves: Vec<(BuildingId, Vec<u32>)> = Vec::new();
        for l in &self.ports.links {
            for b in [l.a, l.b] {
                if works(b) && !serves.iter().any(|s| s.0 == b) {
                    serves.push((b, self.terminal_comps(b)));
                }
            }
        }
        let comps_of = |b: BuildingId| serves.iter().find(|s| s.0 == b).map(|s| s.1.as_slice()).unwrap_or(&[]);
        let who = self.citizens.get(id).map_or(0, |c| c.seed);
        let secs = self.config.traffic_seconds_per_tick;
        // Either end may be a ride (a bus, a car) when it is far.
        let leg = |d: f32| if d <= PIER_WALK { d * 1.25 / walk } else { (d * 1.25 / walk).min(12.0 + d * 1.3 / (7.0 * secs)) };
        let now = self.clock.minute_of_day() as u32;
        let mut best: Option<(f32, FerryPlan)> = None;
        // Every crossing x -> y (either way along a link) and its sailing.
        let mut hops: Vec<(BuildingId, BuildingId, f32)> = Vec::new();
        for l in &self.ports.links {
            if works(l.a) && works(l.b) {
                let sail = self.sail_minutes(l.metres);
                hops.push((l.a, l.b, sail));
                hops.push((l.b, l.a, sail));
            }
        }
        for &(x, y, sail) in &hops {
            if !comps_of(x).contains(&cf) {
                continue;
            }
            let (Some(stop), Some(exit)) = (self.pier_spot(x, who), self.building_entrance(y)) else { continue };
            let first = leg(from.distance(stop));
            let Some(wait) = self.ferry_wait(x, y, now + first.ceil() as u32) else { continue };
            if comps_of(y).contains(&ct) {
                let minutes = first + wait + sail + leg(exit.distance(to));
                if best.as_ref().is_none_or(|(m, _)| minutes < *m) {
                    best = Some((minutes, FerryPlan { board: x, alight: y, stop, exit, wait, sail, walk: from.distance(stop) + exit.distance(to), ends: minutes - wait - sail }));
                }
                continue;
            }
            // [r18-ferries] A second boat on from a network y serves.
            for &(x2, z, sail2) in &hops {
                if x2 == y && z == x || !comps_of(z).contains(&ct) || comps_of(x2).contains(&cf) || !comps_of(x2).iter().any(|c| comps_of(y).contains(c)) {
                    continue;
                }
                let (Some(stop2), Some(exit2)) = (self.pier_spot(x2, who), self.building_entrance(z)) else { continue };
                let change = leg(exit.distance(stop2));
                let at2 = now + (first + wait + sail + change).ceil() as u32;
                let Some(wait2) = self.ferry_wait(x2, z, at2 % 1440) else { continue };
                let minutes = first + wait + sail + change + wait2 + sail2 + leg(exit2.distance(to));
                if best.as_ref().is_none_or(|(m, _)| minutes < *m) {
                    let w = wait + wait2;
                    let s = sail + sail2;
                    best = Some((minutes, FerryPlan { board: x, alight: y, stop, exit, wait: w, sail: s, walk: from.distance(stop) + exit.distance(stop2) + exit2.distance(to), ends: minutes - w - s }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// [r18-ferries] The walk networks terminal `b` serves: its gate's own,
    /// and any other with a pavement or path within `SERVE_REACH` of the
    /// gate on dry land (across its forecourt). A district beside a
    /// terminal whose own stub is a network of its own was stranded on
    /// foot (Harvey's Neo York "Ironbank" side).
    pub fn terminal_comps(&self, b: BuildingId) -> Vec<u32> {
        let Some(gate) = self.building_entrance(b) else { return Vec::new() };
        let mut out: Vec<u32> = self.walk_comp_at(gate).into_iter().collect();
        for (c, n) in self.walk.comps_within(gate, SERVE_REACH) {
            if !out.contains(&c) && self.dry_way(gate, self.walk.nodes[n as usize].pos) {
                out.push(c);
            }
        }
        out
    }

    /// [r18-ferries] Where a rider crosses from terminal `b`'s forecourt to
    /// walk network `comp` (one it serves): its gate, or the nearest point
    /// of that network.
    pub(in crate::world) fn gate_on(&self, b: BuildingId, comp: u32) -> Option<Vec2> {
        let gate = self.building_entrance(b)?;
        if self.walk_comp_at(gate) == Some(comp) {
            return Some(gate);
        }
        self.walk.comps_within(gate, SERVE_REACH).into_iter().find(|(c, _)| *c == comp).map(|(_, n)| self.walk.nodes[n as usize].pos).filter(|p| self.dry_way(gate, *p))
    }

    /// No water on the straight way from `a` to `b` (every 4 m).
    fn dry_way(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / 4.0).ceil().max(1.0) as usize;
        (0..=n).all(|k| !self.landscape.is_water(a.lerp(b, k as f32 / n as f32)))
    }

    /// [ferry-islands] The ferry as a mode: the walk to the pier, the wait,
    /// the crossing and the fare; a calm ride, the deck open to the air.
    pub(in crate::world) fn ferry_option(&self, id: CitizenId, q: &TripQuery, arrive: &dyn Fn(f32) -> u32) -> Option<ModeOption> {
        let p = self.plan_ferry_trip(id, q.from, q.to, arrive)?;
        // Out at night for nothing that matters: not if it means the pier
        // till morning.
        // Nor out across the water for an evening with no boat back after.
        if !matches!(q.purpose, Purpose::Home | Purpose::Work) {
            if p.wait > 90.0 {
                return None;
            }
            let back = self.clock.minute_of_day() as f32 + p.ends + p.wait + p.sail + 210.0;
            let _ = arrive;
            if self.boats_per_minute(p.alight, p.board, back as u32 % 1440) <= 0.0 {
                return None;
            }
        }
        let c = self.citizens.get(id)?;
        let walk = self.config.walk_speed.max(0.1);
        let [sociable, ambition, _, _, curiosity] = crate::vehicle::traits_of(c.seed);
        let minutes = p.ends + p.wait + p.sail;
        let _ = walk;
        let comfort = 3.0 - 6.0 * sociable * 0.5 - 4.0 * curiosity;
        let pain = c.commute.pain_of(TripMode::Ferry);
        let cost = trips::option_cost(minutes, trips::time_weight(ambition), ports::FERRY_FARE, self.money_weight(id), comfort, pain);
        Some(ModeOption { mode: TripMode::Ferry, minutes, money: ports::FERRY_FARE, comfort, pain, cost, plan: ModePlan::Ferry { board: p.board, alight: p.alight, stop: p.stop } })
    }

    // ── on the pier and aboard ───────────────────────────────────────────

    /// [ferry-islands] Set off for a crossing: from near the pier, walk
    /// out onto it; from farther, get to the terminal any way (bus, car,
    /// on foot: a trip of its own) and walk out from there (`reach_pier`).
    /// [r42-hkbugs] False when the terminal is too far to walk to with no
    /// other way there and the trip is not home (`stay_for_want_of_a_way`):
    /// some dozen people a night walked 4.1 km to it all the same.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn set_off_for_pier(&mut self, id: CitizenId, from: Vec2, board: BuildingId, alight: BuildingId, stop: Vec2, target: BuildingId, purpose: Purpose, fresh: bool) -> bool {
        let leg = TransitLeg::Ferry { board, alight };
        if from.distance(stop) <= PIER_WALK {
            self.walk_to_pier(id, from, stop, leg, target, purpose, fresh);
            return true;
        }
        let since = self.clock.tick;
        self.ports.to_pier.retain(|t| t.citizen != id);
        self.ports.to_pier.push(crate::ports::ToPier { citizen: id, board, alight, target, purpose, since });
        self.travel_with(id, Some(board), Purpose::ToStop, true, false, true);
        let going = self.citizens.get(id).is_some_and(|c| c.activity.is_traveling() || c.to_car.is_some() || c.transit.is_some());
        // (A refusal took the crossing off the list.)
        let refused = !self.ports.to_pier.iter().any(|t| t.citizen == id);
        if !going && !refused {
            self.ports.to_pier.retain(|t| t.citizen != id);
            self.walk_to_pier(id, from, stop, leg, target, purpose, fresh);
        }
        !refused
    }

    /// [r18-ferries] Walk to a pier spot: from a network the terminal
    /// serves across its forecourt (not its own), by way of the point
    /// where that network meets it.
    #[allow(clippy::too_many_arguments)]
    fn walk_to_pier(&mut self, id: CitizenId, from: Vec2, stop: Vec2, leg: TransitLeg, target: BuildingId, purpose: Purpose, fresh: bool) {
        let TransitLeg::Ferry { board, .. } = leg else {
            self.walk_to_transit(id, stop, leg, target, purpose, fresh);
            return;
        };
        let here = self.walk_comp_at(from);
        let via = here.filter(|c| self.walk_comp_at(stop) != Some(*c)).and_then(|c| self.gate_on(board, c));
        match via {
            Some(v) => {
                if !self.walk_to_transit(id, v, leg, target, purpose, fresh) {
                    return;
                }
                if let Some(Activity::Traveling { path, .. }) = self.citizens.get_mut(id).map(|c| &mut c.activity) {
                    path.push(stop);
                }
            }
            None => {
                self.walk_to_transit(id, stop, leg, target, purpose, fresh);
            }
        }
    }

    /// [ferry-islands] At terminal `b` on the way to a crossing: out onto
    /// the pier to wait. False when this is not such a trip.
    pub(in crate::world) fn reach_pier(&mut self, id: CitizenId, b: BuildingId) -> bool {
        if self.citizens.get(id).is_none_or(|c| c.transit.is_some()) {
            return false;
        }
        let Some(k) = self.ports.to_pier.iter().position(|t| t.citizen == id && t.board == b) else { return false };
        let t = self.ports.to_pier.remove(k);
        if !self.buildings.contains_key(t.target) || !self.buildings.contains_key(t.alight) {
            return false;
        }
        let who = self.citizens[id].seed;
        let stop = self.pier_spot(b, who).or_else(|| self.building_entrance(b)).unwrap_or(self.citizens[id].pos);
        let c = &mut self.citizens[id];
        c.inside = None;
        c.activity = Activity::Idle;
        self.walk_to_transit(id, stop, TransitLeg::Ferry { board: b, alight: t.alight }, t.target, t.purpose, false);
        true
    }

    /// Take on riders waiting at `at` for `to` into ship `sid`, as many as
    /// it has room for; they pay the fare at the gate.
    pub(in crate::world) fn ferry_board(&mut self, sid: crate::ports::ShipId, at: BuildingId, to: BuildingId) -> u32 {
        let Some(ship) = self.ports.ships.get(sid) else { return 0 };
        let cap = self.ports.port_of(ship.port).map_or(ports::FERRY_CAPACITY, |p| p.kind.ferry_capacity());
        let room = cap.saturating_sub(ship.passengers) as usize;
        if room == 0 {
            return 0;
        }
        let name = self.buildings.get(at).map(|b| b.name.clone()).unwrap_or_default();
        let boarding = self.board_waiting(|t| matches!(t.leg, TransitLeg::Ferry { board, alight } if board == at && alight == to), room, ports::FERRY_FARE, Flow::BusFares, Item::Building(at), &format!("Took the ferry from {name}."));
        if boarding.is_empty() {
            return 0;
        }
        let tick = self.clock.tick;
        let hour = self.clock.minute_of_day() as u32 / 60;
        let n = boarding.len() as u32;
        let mut waits = Vec::with_capacity(boarding.len());
        for &p in &boarding {
            let waited = self.citizens[p].transit.map_or(0, |t| if t.since > 0 { tick.saturating_sub(t.since) } else { 0 });
            waits.push(waited as u32);
            let c = &mut self.citizens[p];
            c.activity = Activity::OnFerry { from: at, to };
            c.inside = None;
            self.ports.missed.remove(&p);
        }
        if let Some(port) = self.ports.ports.values_mut().find(|p| p.building == Some(at)) {
            for w in waits {
                port.timeline.board(hour, 1, w);
            }
        }
        let ship = &mut self.ports.ships[sid];
        ship.riders.extend(boarding);
        ship.passengers += n;
        let (from, dest) = (ship.port, ship.to);
        let s = &mut self.ports.stats;
        s.own_trips_today += n;
        s.ferry_riders_today += n;
        s.ferry_fares_today += n as f32 * ports::FERRY_FARE;
        // Riders boarding on the way back count on the same route.
        if dest.is_some() && at != from {
            self.ports.count_line_riders(from, dest, None, n);
        }
        n
    }

    /// Riders aboard ship `sid` whose crossing ends at `at` step off and go
    /// on (any way they like, as off a bus).
    pub(in crate::world) fn ferry_set_down(&mut self, sid: crate::ports::ShipId, at: BuildingId) {
        let Some(ship) = self.ports.ships.get_mut(sid) else { return };
        let citizens = &self.citizens;
        let (off, keep): (Vec<CitizenId>, Vec<CitizenId>) = std::mem::take(&mut ship.riders).into_iter().partition(|&p| citizens.get(p).is_none_or(|c| matches!(c.activity, Activity::OnFerry { to, .. } if to == at)));
        ship.passengers = ship.passengers.saturating_sub(off.len() as u32);
        ship.riders = keep;
        for p in off {
            self.step_off_ferry(p, at);
        }
    }

    /// One rider off the boat at `at`'s gate, on to where they were going.
    /// [r18-ferries] Across the forecourt onto the network the trip goes
    /// on by, when the terminal serves it; a rider whose trip does not end
    /// on a network this terminal serves changes boats here.
    pub(in crate::world) fn step_off_ferry(&mut self, p: CitizenId, at: BuildingId) {
        let Some(c) = self.citizens.get(p) else { return };
        let target = c.transit.map(|t| t.target);
        let goal = target.and_then(|t| self.building_entrance(t)).and_then(|e| self.walk_comp_at(e));
        let pos = goal.and_then(|g| self.gate_on(at, g)).or_else(|| self.building_entrance(at)).unwrap_or(c.pos);
        if goal.is_some_and(|g| !self.terminal_comps(at).contains(&g)) {
            self.ports.stats.changes_today += 1;
        }
        let c = &mut self.citizens[p];
        c.pos = pos;
        c.prev_pos = pos;
        c.activity = Activity::Idle;
        c.inside = None;
        let Some(trip) = c.transit.take() else { return };
        self.travel_to_impl(p, Some(trip.target), trip.purpose, true, false);
    }

    /// Riders on a boat that is gone (pulled out of service, or a save
    /// from before ships were kept): set down at the pier they were sailing to.
    pub(in crate::world) fn ferries_after_load(&mut self) {
        // [r18-ferries] (Drivers with their cars in the lanes or on a deck
        // are the car queue's: `car_queue_after_load`.)
        let in_cars: std::collections::BTreeSet<CitizenId> = self.ports.car_queue.iter().filter_map(|q| match q.who {
            crate::ports::Crossing::Resident { citizen, .. } => Some(citizen),
            _ => None,
        }).collect();
        let aboard: Vec<(CitizenId, BuildingId)> = self.citizens.iter().filter_map(|(id, c)| match c.activity {
            Activity::OnFerry { to, .. } => Some((id, to)),
            _ => None,
        }).filter(|(id, _)| !in_cars.contains(id) && !self.ports.ships.values().any(|s| s.riders.contains(id))).collect();
        for (id, to) in aboard {
            if self.buildings.contains_key(to) {
                self.step_off_ferry(id, to);
            } else {
                let pos = self.citizens[id].pos;
                self.citizens[id].transit = None;
                self.strand_driver(id, pos);
            }
        }
    }

    /// [ferry-islands] Every ten minutes while ferries run: anyone still
    /// waiting on the pier when the last boat has gone settles in for the
    /// night (said once); and nobody is left aboard a boat that is gone.
    pub(in crate::world) fn step_ferry_piers(&mut self) {
        let tick = self.clock.tick;
        if tick % 10 != 7 {
            return;
        }
        if self.ports.links.is_empty() {
            // [RS2] The last crossing went: the car lanes still empty.
            if tick % 30 == 7 && !self.ports.car_queue.is_empty() {
                self.car_queue_after_load();
            }
            return;
        }
        if tick % 30 == 7 {
            self.ferries_after_load();
            self.car_queue_after_load();
            // Trips to a pier that never got there.
            let citizens = &self.citizens;
            self.ports.to_pier.retain(|t| citizens.contains_key(t.citizen) && tick < t.since + 8 * 60);
        }
        let m = self.clock.minute_of_day() as u32;
        self.catch_the_last_boat(m);
        let waiting: Vec<(CitizenId, BuildingId, BuildingId)> = self.citizens.iter().filter(|(id, c)| matches!(c.activity, Activity::Waiting { .. }) && !self.ports.missed.contains(id)).filter_map(|(id, c)| match c.transit.map(|t| t.leg) {
            Some(TransitLeg::Ferry { board, alight }) => Some((id, board, alight)),
            _ => None,
        }).collect();
        for (id, board, alight) in waiting {
            if self.boats_per_minute(board, alight, m) > 0.0 {
                continue;
            }
            self.ports.missed.insert(id);
            self.ports.stats.missed_last_boat_today += 1;
            if let Some(p) = self.ports.ports.values_mut().find(|p| p.building == Some(board)) {
                p.timeline.miss(m / 60, 1);
            }
            let first = self.ports.port_of(board).map(|p| p.schedule().next_running(tick, crate::timetable::Kind::Ferry)).unwrap_or(tick);
            let text = format!("Missed the last boat. First one's at {}. Long night on the pier.", crate::timetable::hm((first % 1440) as u32));
            let c = &mut self.citizens[id];
            c.thought = text.clone();
            c.remember(tick, text.clone());
            c.commute.feel(TripMode::Ferry, 3.0);
            self.concerns.said(tick, id, &self.citizens[id], crate::concerns::Concern::Commute, 0.6, &text);
        }
    }

    /// [ferry-islands] Islanders out on the mainland (at a shop, a night
    /// out, a bench, or at work on a late shift) set off home when the last
    /// boats for their island stop within two hours (a terminal sends a boat every hour and a half or so).
    fn catch_the_last_boat(&mut self, m: u32) {
        if self.connectivity.islands.is_empty() {
            return;
        }
        // Islands whose boats from the mainland stop within the hour.
        let closing: Vec<usize> = (0..self.connectivity.islands.len())
            .filter(|&k| {
                let i = &self.connectivity.islands[k];
                let runs = |t: u32| i.mainland.iter().any(|&o| i.terminals.iter().any(|&x| self.boats_per_minute(o, x, t % 1440) > 0.0));
                runs(m) && !runs(m + LAST_BOAT_LEAD)
            })
            .collect();
        if closing.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        let going: Vec<(CitizenId, BuildingId)> = self
            .citizens
            .iter()
            .filter(|(_, c)| matches!(c.activity, Activity::Visiting(_) | Activity::Sitting { .. } | Activity::Working | Activity::Idle) && !c.asleep)
            .filter_map(|(id, c)| {
                let home = c.home?;
                let k = self.island_of(home)?;
                if !closing.contains(&k) || c.inside.is_some_and(|b| self.island_of(b) == Some(k)) {
                    return None;
                }
                // Out on the mainland, not on the island's own ground.
                let here = c.inside.and_then(|b| self.building_entrance(b)).unwrap_or(c.pos);
                (self.walk_comp_at(here) != Some(self.connectivity.islands[k].comp)).then_some((id, home))
            })
            .collect();
        for (id, home) in going {
            let c = &mut self.citizens[id];
            let leaving_work = matches!(c.activity, Activity::Working);
            c.thought = if leaving_work { "Off early to make the last boat home.".to_string() } else { "Last boat soon. Better head for the pier.".to_string() };
            c.next_decision_tick = tick + 1;
            self.travel_to(id, Some(home), Purpose::Home);
        }
    }

    /// [r42-hkbugs] (B14) `catch_the_last_boat` for everyone else: people out
    /// too far from home to walk back (`WALK_FAR`), with no car or bike by
    /// them, set off for home while the metro, a train or a bus still takes
    /// them there. (In the Hong Kong run some 400 a night came out of the
    /// bars over the harbor to a shut metro and walked till noon.) Not the
    /// police, fire, ambulance and dispatch crews on shift: they see it out.
    pub(in crate::world) fn catch_the_last_train(&mut self) {
        if self.subway.lines.is_empty() && self.stations.is_empty() && self.transit.routes.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        let doors = self.metro_doors();
        let last_ride = |(id, c): (CitizenId, &crate::citizens::Citizen)| -> Option<(CitizenId, BuildingId)> {
            if !matches!(c.activity, Activity::Visiting(_) | Activity::Sitting { .. } | Activity::Working | Activity::Idle) || c.asleep || c.home.is_none() || c.inside == c.home {
                return None;
            }
            if matches!(c.activity, Activity::Working) && c.work.and_then(|w| self.buildings.get(w)?.service).is_some_and(|s| s.kind.emergency()) {
                return None;
            }
            let home = c.home.filter(|h| self.held(id).is_none() && self.island_of(*h).is_none())?;
            let door = self.building_entrance(home)?;
            let here = c.inside.and_then(|b| self.building_entrance(b)).unwrap_or(c.pos);
            if self.on_foot(here, door) <= trips::travel::WALK_FAR || self.car_ready(id, here).is_some() || self.bike_here(id, here) {
                return None;
            }
            (self.rides_at(&doors, here, door, tick) && !self.rides_at(&doors, here, door, tick + LAST_BOAT_LEAD as u64)).then_some((id, home))
        };
        // [r44-tick] Side by side: two trips planned for everyone out far
        // from home (215 ms every half hour with big82's metro).
        let people: Vec<(CitizenId, &crate::citizens::Citizen)> = self.citizens.iter().collect();
        let going: Vec<(CitizenId, BuildingId)> = crate::par::runs(&people, 4, 1024, |some| some.iter().filter_map(|&x| last_ride(x)).collect());
        for (id, home) in going {
            let c = &mut self.citizens[id];
            c.thought = if matches!(c.activity, Activity::Working) { "Off early for the last ride home.".to_string() } else { "Last ride home soon. Better go.".to_string() };
            c.next_decision_tick = tick + 1;
            self.travel_to(id, Some(home), Purpose::Home);
        }
    }

    /// [r42-hkbugs] Does the metro, a train or a bus take someone setting off
    /// at tick `when` from `from` to `to`? (`doors`: `metro_doors`.)
    pub(in crate::world) fn rides_at(&self, doors: &super::subway::MetroDoors, from: Vec2, to: Vec2, when: u64) -> bool {
        let m = (when % crate::clock::MINUTES_PER_DAY) as u32;
        self.plan_subway_trip_by(doors, from, to, when).is_some()
            || (self.rail.headway_at(m).is_some() && self.plan_rail_trip(from, to).is_some())
            || (self.economy.transit.buses > 0 && self.transit.plan_trip_when(from, to, &|r, _| r.buses_at(m) > 0).is_some())
    }

    // ── freight ──────────────────────────────────────────────────────────

    /// [ferry-islands] The island (index) a building's lot is on.
    pub fn island_of(&self, b: BuildingId) -> Option<usize> {
        let lot = self.buildings.get(b)?.lot;
        self.connectivity.island_lots.get(&lot).copied()
    }

    /// [ferry-islands] A load for `cargo.to` that no road reaches from
    /// where it sets off: when `cargo.to` is on an island, it waits at the
    /// mainland terminal of the crossing (true); false when no ferry helps.
    pub(in crate::world) fn queue_ferry_load(&mut self, from_building: Option<BuildingId>, cargo: crate::traffic::Cargo) -> bool {
        let Some(k) = self.island_of(cargo.to) else { return false };
        let island = &self.connectivity.islands[k];
        // From a business on an island (this one or another): not by boat.
        if from_building.is_some_and(|b| self.island_of(b).is_some()) {
            return false;
        }
        // The mainland end with the shortest crossing, a car ferry first.
        let mut best: Option<(bool, f32, BuildingId, BuildingId)> = None;
        for &t in &island.terminals {
            for l in self.ferry_links_at(t) {
                let Some(m) = l.other(t) else { continue };
                if !island.mainland.contains(&m) {
                    continue;
                }
                let key = (!l.cars, l.metres);
                if best.is_none_or(|(c, d, _, _)| key < (c, d)) {
                    best = Some((!l.cars, l.metres, m, t));
                }
            }
        }
        let Some((_, _, at, to)) = best else { return false };
        let since = self.clock.tick;
        self.ports.ferry_freight.push(FerryLoad { at, to, cargo, since });
        true
    }

    /// [ferry-islands] Loads at `at` for `to` go aboard ship `sid`: lorries
    /// onto a car ferry's deck, pallets into a passenger boat's hold.
    pub(in crate::world) fn ferry_load_freight(&mut self, sid: crate::ports::ShipId, at: BuildingId, to: BuildingId) {
        if self.ports.ferry_freight.is_empty() {
            return;
        }
        let Some(ship) = self.ports.ships.get(sid) else { return };
        let car = ship.kind == ShipKind::CarFerry;
        let deck = self.ports.port_of(ship.port).map_or(0, |p| p.kind.car_deck());
        let room = if car { (deck / ports::LORRY_LANES).max(1) as usize } else { ports::HOLD_LOADS };
        let room = room.saturating_sub(ship.cargo.len());
        if room == 0 {
            return;
        }
        let mut taken = Vec::new();
        let mut keep = Vec::new();
        for l in std::mem::take(&mut self.ports.ferry_freight) {
            if l.at == at && l.to == to && taken.len() < room {
                taken.push(l.cargo);
            } else {
                keep.push(l);
            }
        }
        self.ports.ferry_freight = keep;
        let ship = &mut self.ports.ships[sid];
        if car {
            ship.cars += taken.len() as u32;
        }
        ship.cargo.extend(taken);
    }

    /// [ferry-islands] Ship `sid` alongside at `at`: the loads for there come
    /// off; off a car ferry each lorry drives on to its door, off a passenger
    /// boat porters carry the pallets.
    pub(in crate::world) fn ferry_unload_freight(&mut self, sid: crate::ports::ShipId, at: BuildingId) {
        let Some(ship) = self.ports.ships.get_mut(sid) else { return };
        if ship.cargo.is_empty() || !ship.kind.is_ferry() {
            return;
        }
        let car = ship.kind == ShipKind::CarFerry;
        let loads = std::mem::take(&mut ship.cargo);
        if car {
            ship.cars = ship.cars.saturating_sub(loads.len() as u32);
        }
        let n = loads.len() as u32;
        self.ports.stats.loads_ferried_today += n;
        for cargo in loads {
            if car && self.lorry_off_ferry(at, cargo) {
                self.ports.stats.lorries_ferried_today += 1;
                continue;
            }
            self.deliver(cargo);
        }
    }

    /// A lorry off the car deck at terminal `at`, driving on to `cargo.to`;
    /// false when no street on the island leads there.
    fn lorry_off_ferry(&mut self, at: BuildingId, cargo: crate::traffic::Cargo) -> bool {
        let Some((s0, p0)) = self.truck_stop(at) else { return false };
        let Some((s1, p1)) = self.truck_stop(cargo.to) else { return false };
        let Some((route, a, b)) = self.traffic.net.find_route(s0, p0, s1, p1) else { return false };
        let to_site = self.buildings.get(cargo.to).is_some_and(|b| b.construction.is_some());
        let id = self.traffic.spawn_car(CitizenId::default(), Some(cargo), route, a, b, 7);
        let mut rng = crate::vehicle::model_rng(self.clock.tick, id.data().as_ffi());
        self.traffic.cars[id].model = crate::vehicle::VehicleModel::for_cargo(cargo.resource, None, to_site, true, &mut rng);
        if to_site {
            if let Some(c) = self.builder_colour(cargo.to) {
                self.traffic.cars[id].model.livery = crate::vehicle::Livery::fleet(crate::vehicle::Livery::Construction, c);
            }
        }
        true
    }

    /// [ferry-islands] The terminal a lorry on the island of building `at`
    /// drives back to for the car ferry off it (None off the islands, or
    /// with no car ferry: then it is not on the island at all).
    pub(in crate::world) fn island_pier_for(&self, at: BuildingId) -> Option<BuildingId> {
        let k = self.island_of(at)?;
        let i = &self.connectivity.islands[k];
        i.terminals.iter().copied().find(|t| self.ports.kind_of(*t).is_some_and(|k| k.car_deck() > 0))
    }

    /// [ferry-islands] Can a building site's crews and materials get there
    /// by ferry (its lot is on an island with boats to the city)?
    pub(in crate::world) fn island_supplied(&self, bid: BuildingId) -> bool {
        self.island_of(bid).is_some_and(|k| !self.connectivity.islands[k].mainland.is_empty())
    }

    /// [ferry-islands] A load that waited at the pier for days (its boat
    /// stopped calling, the terminal went): delivered as it would have been
    /// with no way there at all.
    pub(in crate::world) fn daily_ferry_freight(&mut self) {
        // [r18-ferries] And the car queues, whether or not boats still sail.
        self.car_queue_after_load();
        let tick = self.clock.tick;
        let (stale, keep): (Vec<FerryLoad>, Vec<FerryLoad>) = std::mem::take(&mut self.ports.ferry_freight).into_iter().partition(|l| tick > l.since + 2 * 1440 || !self.buildings.contains_key(l.at) || !self.buildings.contains_key(l.to));
        self.ports.ferry_freight = keep;
        for l in stale {
            self.deliver(l.cargo);
        }
    }

    // ── island life ──────────────────────────────────────────────────────

    /// [ferry-islands] Minutes of a crossing from island `k` now: the
    /// shortest sailing and the wait for it.
    pub(in crate::world) fn island_crossing(&self, k: usize, m: u32) -> Option<(f32, f32)> {
        let island = self.connectivity.islands.get(k)?;
        let mut best: Option<(f32, f32)> = None;
        for &t in &island.terminals {
            for l in self.ferry_links_at(t) {
                let Some(o) = l.other(t).filter(|o| island.mainland.contains(o)) else { continue };
                let Some(wait) = self.ferry_wait(t, o, m) else { continue };
                let sail = self.sail_minutes(l.metres);
                if best.is_none_or(|(s, w)| sail + wait < s + w) {
                    best = Some((sail, wait));
                }
            }
        }
        best
    }

    /// [ferry-islands] How much a household of `people` (age, seed, job)
    /// would like an island home `home`: 0..1. Retirees and the quiet
    /// like it; jobs on the island suit; a long crossing to work, or boats
    /// that stop before a shift ends (or start after it begins), do not.
    pub(in crate::world) fn island_appeal(&self, people: &[(u8, u64, Option<BuildingId>, f32)], home: BuildingId) -> f32 {
        let Some(k) = self.island_of(home) else { return 1.0 };
        let mut appeal: f32 = 0.45;
        let adults: Vec<&(u8, u64, Option<BuildingId>, f32)> = people.iter().filter(|p| LifeStage::of_age(p.0) != LifeStage::Child).collect();
        if adults.iter().all(|p| LifeStage::of_age(p.0) == LifeStage::Retiree) {
            appeal += 0.3;
        }
        // The quiet: the less sociable and the more cautious.
        if let Some(p) = adults.first() {
            let [sociable, _, _, caution, _] = crate::vehicle::traits_of(p.1);
            appeal += 0.25 * (caution - sociable);
        }
        let (sail, wait) = self.island_crossing(k, 8 * 60).unwrap_or((60.0, 60.0));
        for p in &adults {
            let Some(job) = p.2 else { continue };
            if self.island_of(job) == Some(k) {
                appeal += 0.15;
                continue;
            }
            appeal -= ((sail + wait - 15.0) / 60.0).clamp(0.0, 0.5);
            // The boats there and back round the shift.
            let Some(b) = self.buildings.get(job) else { continue };
            let shift = b.shift_of(p.1, None);
            if shift == crate::clock::Hours::ALWAYS {
                continue;
            }
            let (start, end) = (shift.open as u32 * 60, shift.close as u32 * 60);
            let t = &self.connectivity.islands[k];
            let runs = |m: u32| t.terminals.iter().any(|&x| t.mainland.iter().any(|&y| self.boats_per_minute(x, y, m % 1440) > 0.0));
            if !runs(start.saturating_sub(60)) || !runs(end + 30) {
                appeal -= 0.45;
            }
        }
        appeal.clamp(0.0, 1.0)
    }

    /// [ferry-islands] Does the household take island home `home`? By its
    /// liking (`island_appeal`) against a hash of who they are and where.
    pub(in crate::world) fn takes_island_home(&self, people: &[(u8, u64, Option<BuildingId>, f32)], home: BuildingId) -> bool {
        if self.island_of(home).is_none() {
            return true;
        }
        let who = people.first().map_or(0, |p| p.1);
        unit(mix(who ^ 0x15_1A4D, home.data().as_ffi())) < self.island_appeal(people, home)
    }

    /// [ferry-islands] Once a day: a household on an island whose earners
    /// the crossing has worn down moves to the mainland, if a home there
    /// suits (a hash of the household and the day decides).
    pub(in crate::world) fn island_move(&mut self, hid: HouseholdId, income: f32) -> bool {
        let Some(home) = self.households.get(hid).and_then(|h| h.home) else { return false };
        let Some(k) = self.island_of(home) else { return false };
        let members = self.households[hid].members.clone();
        let worn = members.iter().filter_map(|m| self.citizens.get(*m)).any(|c| c.work.is_some_and(|w| self.island_of(w) != Some(k)) && c.commute.pain_of(TripMode::Ferry) > FERRY_MOVE_PAIN);
        if !worn || unit(mix(hid.data().as_ffi() ^ 0xFE_4417, self.clock.day())) >= FERRY_MOVE_CHANCE {
            return false;
        }
        let tier = self.buildings.get(home).map_or(Tier::Low, |b| b.tier);
        let budget = income * trips::AFFORDABLE_SHARE;
        let to = self
            .buildings
            .iter()
            .filter(|(id, b)| *id != home && self.offers_home(b) && b.tier >= tier && self.rent_felt(Some(hid), *id) <= budget)
            .filter(|(id, _)| self.island_of(*id).is_none())
            .min_by(|a, b| a.1.rent.total_cmp(&b.1.rent).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id);
        let Some(to) = to else { return false };
        self.move_household(hid, to, "Sick of the ferry twice a day. Moved to {} on the mainland.");
        self.ports.stats.islanders_moved_off_today += 1;
        true
    }

    /// [ferry-islands] Once a day: someone on the mainland with a job on an
    /// island the crossing has worn down (the boats do not run round their
    /// shift) gives it up; a hash of them and the day decides.
    pub(in crate::world) fn island_job_quit(&mut self, m: CitizenId) {
        let Some(c) = self.citizens.get(m) else { return };
        let Some(job) = c.work else { return };
        let Some(k) = self.island_of(job) else { return };
        if c.home.is_some_and(|h| self.island_of(h) == Some(k)) || c.commute.pain_of(TripMode::Ferry) <= FERRY_MOVE_PAIN {
            return;
        }
        if unit(mix(c.seed ^ 0x0F_F15E, self.clock.day())) >= FERRY_MOVE_CHANCE {
            return;
        }
        let name = self.buildings.get(job).map(|b| b.name.clone()).unwrap_or_default();
        // Off the staff list too (lay_off only clears the person's side).
        if let Some(b) = self.buildings.get_mut(job) {
            b.workers.retain(|w| *w != m);
        }
        self.lay_off(m, Some(format!("Gave up the job at {name}. The ferry there and back was killing me.")));
        self.ports.stats.island_jobs_quit_today += 1;
    }

    /// [ferry-islands] A job on the citizen's own island, if one is open.
    pub(in crate::world) fn island_job_for(&mut self, id: CitizenId) -> Option<BuildingId> {
        let k = self.citizens.get(id)?.home.and_then(|h| self.island_of(h))?;
        let lots = &self.connectivity.islands.get(k)?.lots;
        let mut open: Vec<BuildingId> = lots.iter().filter_map(|l| self.lots.get(*l).and_then(|l| l.building)).filter(|b| self.buildings.get(*b).is_some_and(|x| x.free_jobs() > 0 && (x.operating() || x.construction.is_some()))).collect();
        open.sort();
        open.dedup();
        if open.is_empty() {
            return None;
        }
        let c = &self.citizens[id];
        Some(open[(mix(c.seed, self.clock.tick) % open.len() as u64) as usize])
    }

    /// [ferry-islands] The land on an island: quiet, with water all round,
    /// worth more, less what the crossing costs in time.
    pub(super) fn splat_islands(&self, b: &mut crate::land_value::LandValueBuilder) {
        for k in 0..self.connectivity.islands.len() {
            let (sail, wait) = self.island_crossing(k, 8 * 60).unwrap_or((60.0, 60.0));
            let w = ISLAND_CALM - (sail + wait - CALM_MINUTES).max(0.0) * PER_FERRY_MINUTE;
            for l in &self.connectivity.islands[k].lots {
                if let Some(lot) = self.lots.get(*l) {
                    b.splat(lot.center, 50.0, w * 0.5);
                }
            }
        }
    }

    /// [ferry-islands] Every island, for the panels and the remote API.
    pub fn islands(&self) -> Vec<IslandInfo> {
        let m = self.clock.minute_of_day() as u32;
        self.connectivity
            .islands
            .iter()
            .enumerate()
            .map(|(k, i)| {
                let has = |kind: crate::services::ServiceKind| i.buildings.iter().any(|b| self.buildings.get(*b).is_some_and(|x| x.service.is_some_and(|s| s.kind == kind)));
                let crossing = self.island_crossing(k, m);
                let name = i.terminals.first().and_then(|t| self.buildings.get(*t)).map_or_else(|| "An island".to_string(), |b| format!("The island by {}", b.name));
                IslandInfo {
                    center: i.center,
                    name,
                    terminals: i.terminals.clone(),
                    mainland: i.mainland.clone(),
                    car_ferry: i.car_ferry,
                    buildings: i.buildings.len() as u32,
                    residents: i.residents,
                    workers: i.workers,
                    sail_minutes: crossing.map_or(0.0, |c| c.0),
                    wait_minutes: crossing.map(|c| c.1),
                    police: has(crate::services::ServiceKind::Police),
                    fire: has(crate::services::ServiceKind::Fire),
                    health: has(crate::services::ServiceKind::Health),
                    loads_waiting: self.ports.ferry_freight.iter().filter(|l| i.terminals.contains(&l.to)).count() as u32,
                }
            })
            .collect()
    }

    /// [ferry-islands] Find the islands among the walk networks cut off
    /// from the main one: a network with a ferry terminal that has boats
    /// to a terminal on the main network. `comps` gives each lot's walk
    /// networks. Returns the islands (lots, buildings and people filled in
    /// by the caller's groups).
    pub(in crate::world) fn find_islands(&self, main: u32, comps: &HashMap<LotId, Vec<u32>>) -> Vec<Island> {
        let mut out: Vec<Island> = Vec::new();
        if self.ports.links.is_empty() {
            return out;
        }
        // [r18-ferries] With the networks each terminal serves across its
        // forecourt (`terminal_comps`): each one cut off from the main
        // network is an island of its own.
        let comps_of = |b: BuildingId| {
            let mut v: Vec<u32> = self.buildings.get(b).and_then(|x| comps.get(&x.lot)).cloned().unwrap_or_default();
            for c in self.terminal_comps(b) {
                if !v.contains(&c) {
                    v.push(c);
                }
            }
            v.sort();
            v
        };
        let works = |b: BuildingId| self.ports.port_of(b).is_some_and(|p| p.works());
        for l in &self.ports.links {
            for (x, y) in [(l.a, l.b), (l.b, l.a)] {
                let (cx, cy) = (comps_of(x), comps_of(y));
                if cx.is_empty() || cx.contains(&main) || !cy.contains(&main) || !works(x) || !works(y) {
                    continue;
                }
                for &comp in &cx {
                    match out.iter_mut().find(|i| i.comp == comp) {
                        Some(i) => {
                            if !i.terminals.contains(&x) {
                                i.terminals.push(x);
                            }
                            if !i.mainland.contains(&y) {
                                i.mainland.push(y);
                            }
                            i.car_ferry |= l.cars;
                        }
                        None => out.push(Island { comp, terminals: vec![x], mainland: vec![y], car_ferry: l.cars, ..Default::default() }),
                    }
                }
            }
        }
        out
    }
}
