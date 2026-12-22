//! [ferry-routes] The city's water network as lines: every ferry route
//! (between two terminals in town, or from a terminal out to a town off
//! the map) and every shipping lane (a port's way in from elsewhere), with
//! the water path each sails, which ships are on it, how often it runs,
//! when the next boat leaves and how many people it carried today.
//!
//! Ferries are not timetabled: a terminal sends its next boat a headway
//! after the last and takes turns between its destinations
//! (`World::dispatch_ships`). The headway and next departure here replay
//! that rotation forward. [sweep-sim] The first departure waits for the
//! terminal's boats as they are now: one at the pier must leave first, and
//! with both out the next waits for the first one home (their remaining
//! dwell and water to sail).
//!
//! Working out the paths runs the water router, so callers keep a
//! `WaterNet` and rebuild it only when `water_net_signature` changes.

use super::*;
use crate::ports::{self, PortKind, Ship, ShipId, ShipKind};
use std::hash::{Hash, Hasher};

/// The far end of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEnd {
    /// Another terminal in town.
    Terminal(BuildingId),
    /// A town off the map (index into the terminal's `Port::remote`).
    Town(u8),
    /// Off the map for a freighter (no named port).
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Ferry,
    Freight,
}

/// One route on the water.
#[derive(Clone, Debug)]
pub struct WaterLine {
    pub kind: LineKind,
    /// The dock it is drawn from (for a route between two terminals, the
    /// one placed first).
    pub from: BuildingId,
    pub to: LineEnd,
    /// The water path from `from`'s berth to the far end; a route off the
    /// map runs on out of sight.
    pub path: Vec<Vec2>,
    /// Both ends are working docks, so boats sail it.
    pub running: bool,
    /// A colour index: ferry routes in turn, in network order.
    pub color: u8,
    /// [r24-tiles] The box the line is in sight in (lowest corner, highest):
    /// the city's land and `SIGHT_MARGIN` round it ([`sight_of`]).
    pub sight: (Vec2, Vec2),
}

/// Points of a line further out than this past the city's land are out of
/// sight; drawing stops.
pub const SIGHT_MARGIN: f32 = 120.0;
/// Points of a line further out than this are out of sight on the start
/// map (no land bought); drawing stops.
pub const VISIBLE_HALF: f32 = crate::landscape::LAND_HALF + SIGHT_MARGIN;

/// [r24-tiles] Where lines are in sight on `land`: the bounds of the land
/// owned (the start map's, `VISIBLE_HALF`, until land is bought), and
/// `SIGHT_MARGIN` round them. A line from a dock on a bought tile was cut
/// off at the start map's edge (or not drawn at all).
pub fn sight_of(land: &crate::landscape::Landscape) -> (Vec2, Vec2) {
    let (lo, hi) = land.owned_bounds();
    (lo - Vec2::splat(SIGHT_MARGIN), hi + Vec2::splat(SIGHT_MARGIN))
}

impl WaterLine {
    /// Does the line call at dock `b`?
    pub fn serves(&self, b: BuildingId) -> bool {
        self.from == b || self.to == LineEnd::Terminal(b)
    }

    /// The other end, seen from `b` (one of its ends).
    pub fn other_end(&self, b: BuildingId) -> LineEnd {
        if self.from == b { self.to } else { LineEnd::Terminal(self.from) }
    }

    /// Is `s` a boat on this line?
    pub fn carries(&self, s: &Ship) -> bool {
        match self.kind {
            LineKind::Freight => s.kind == ShipKind::Freighter && s.port == self.from,
            LineKind::Ferry => {
                s.kind.is_ferry()
                    && match self.to {
                        LineEnd::Terminal(t) => (s.port == self.from && s.to == Some(t)) || (s.port == t && s.to == Some(self.from)),
                        LineEnd::Town(k) => s.port == self.from && s.remote == Some(k),
                        LineEnd::Elsewhere => false,
                    }
            }
        }
    }

    /// The path as far as it is in sight: cut where it leaves its
    /// [`sight`](Self::sight) on its way out.
    pub fn visible(&self) -> Vec<Vec2> {
        let (lo, hi) = self.sight;
        let inside = |p: Vec2| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y;
        let mut out = Vec::with_capacity(self.path.len());
        for (i, &p) in self.path.iter().enumerate() {
            if inside(p) {
                out.push(p);
                continue;
            }
            if let Some(&a) = (i > 0).then(|| &self.path[i - 1]).filter(|a| inside(**a)) {
                // Step out to the line of sight by halving.
                let (mut lo, mut hi) = (0.0f32, 1.0f32);
                for _ in 0..16 {
                    let m = (lo + hi) * 0.5;
                    if inside(a.lerp(p, m)) { lo = m } else { hi = m }
                }
                out.push(a.lerp(p, lo));
            }
            if i > 0 {
                break;
            }
        }
        out
    }
}

/// Every line on the water.
#[derive(Clone, Debug, Default)]
pub struct WaterNet {
    pub lines: Vec<WaterLine>,
}

impl WaterNet {
    /// Lines that call at dock `b`, by index.
    pub fn at(&self, b: BuildingId) -> Vec<usize> {
        (0..self.lines.len()).filter(|&i| self.lines[i].serves(b)).collect()
    }

    /// The line a ship is sailing, if it is a ferry or freighter on one.
    pub fn of_ship(&self, s: &Ship) -> Option<usize> {
        self.lines.iter().position(|l| l.carries(s))
    }

    fn find(&self, from: BuildingId, to: LineEnd) -> Option<usize> {
        self.lines.iter().position(|l| {
            (l.from == from && l.to == to) || matches!(to, LineEnd::Terminal(t) if l.from == t && l.to == LineEnd::Terminal(from))
        })
    }
}

/// A line as seen from one of its docks, for the inspector and the API.
#[derive(Clone, Debug)]
pub struct LineInfo {
    pub line: usize,
    pub kind: LineKind,
    pub end: LineEnd,
    pub end_name: String,
    /// Where the far end is (its berth, or where the route leaves sight).
    pub end_at: Vec2,
    pub running: bool,
    /// Boats on the line now.
    pub ships: Vec<ShipId>,
    /// Minutes between boats on the line (both ends' together), on the
    /// rotation as it stands.
    pub headway: Option<u64>,
    /// Tick of the next boat out from this dock on the line.
    pub next_departure: Option<u64>,
    /// [r18-ferries] Why that boat goes then: on its turn, called here by
    /// the people waiting, an extra sailing for a crowd, or an emergency.
    pub next_why: Sailing,
    /// [r18-ferries] Waiting now for this crossing at this dock: people on
    /// the pier and vehicles in the lanes.
    pub waiting: u32,
    pub cars_waiting: u32,
    /// People carried on the line today (both ways), for a ferry.
    pub passengers_today: u32,
    /// Length of the water path in sight, in metres.
    pub length: f32,
}

/// [r18-ferries] Why a sailing goes when it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sailing {
    /// On the terminal's rotation, a headway after the last.
    #[default]
    Turn,
    /// Sent to this crossing out of turn: enough people waiting for it
    /// (`CALL_DEMAND`), or the last sweep of the evening.
    Called,
    /// Before its headway is up, for a crowd on the pier (paid for:
    /// `FERRY_RUN_COST`).
    Extra,
    /// At once, day or night, for an emergency unit in the lanes.
    Emergency,
}

impl Sailing {
    pub fn label(self) -> &'static str {
        match self {
            Sailing::Turn => "",
            Sailing::Called => "called",
            Sailing::Extra => "extra sailing",
            Sailing::Emergency => "emergency sailing",
        }
    }
}

/// Turns of the rotation replayed for a headway: enough for every
/// destination to come round a few times.
const ROTATION_TURNS: u32 = 48;

/// [sweep-sim] Metres between the bands of routes that share a water path
/// (two towns off the same edge of the map), and how far out from the pier
/// they ease apart.
const SHARED_BAND_GAP: f32 = 16.0;
const SHARED_BAND_EASE: f32 = 160.0;

/// [sweep-sim] `path` moved `off` metres to its left, eased in over the
/// first `SHARED_BAND_EASE` metres so it still leaves from the pier.
fn eased_offset(path: &[Vec2], off: f32) -> Vec<Vec2> {
    let shifted = crate::geom::offset_polyline(path, off);
    let mut along = 0.0;
    path.iter()
        .enumerate()
        .map(|(i, &p)| {
            if i > 0 {
                along += p.distance(path[i - 1]);
            }
            let t = (along / SHARED_BAND_EASE).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            p.lerp(shifted[i], t)
        })
        .collect()
}

impl World {
    /// [ferry-routes] Changes whenever a line could have: a dock built or
    /// gone, one starting or stopping working, a terminal's towns.
    pub fn water_net_signature(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in self.ports.ports.values() {
            if !matches!(p.kind, PortKind::FerryTerminal | PortKind::FerryTerminalLarge | PortKind::ShippingPort) {
                continue;
            }
            (p.kind as u8).hash(&mut h);
            p.building.map(key64).hash(&mut h);
            p.berth.x.to_bits().hash(&mut h);
            p.berth.y.to_bits().hash(&mut h);
            p.works().hash(&mut h);
            for t in &p.remote {
                t.name.hash(&mut h);
                (t.edge as u8).hash(&mut h);
            }
        }
        self.landscape.params.seed.hash(&mut h);
        // [r39-people] The beaches and piers they go around.
        for b in self.shore.beaches.keys().chain(self.shore.jetties.keys()) {
            b.hash(&mut h);
        }
        self.attractions.piers.len().hash(&mut h);
        // [r24-tiles] Land bought moves where the lines go out of sight.
        self.landscape.tiles.hash(&mut h);
        h.finish()
    }

    /// [ferry-routes] Every ferry route and shipping lane, with its water
    /// path. Runs the water router once for all of them: keep the result
    /// while `water_net_signature` stands.
    pub fn water_net(&self) -> WaterNet {
        let docks: Vec<&ports::Port> = self.ports.ports.values().filter(|p| p.building.is_some_and(|b| self.buildings.contains_key(b))).collect();
        let terminals: Vec<&ports::Port> = docks.iter().copied().filter(|p| p.kind.is_ferry()).collect();
        let shipping: Vec<&ports::Port> = docks.iter().copied().filter(|p| p.kind == PortKind::ShippingPort).collect();
        let mut pairs: Vec<(Vec2, Option<Vec2>)> = Vec::new();
        let mut pair_ends: Vec<(usize, usize)> = Vec::new();
        for i in 0..terminals.len() {
            for j in i + 1..terminals.len() {
                pairs.push((terminals[i].berth, Some(terminals[j].berth)));
                pair_ends.push((i, j));
            }
        }
        for p in &shipping {
            pairs.push((p.berth, None));
        }
        let outs: Vec<Vec2> = terminals.iter().filter(|p| !p.remote.is_empty()).map(|p| p.berth).collect();
        let (mut routes, mut routes_out) = self.landscape.water_routes_batch(&pairs, &outs);
        // [r39-people] The way the boats take (`dispatch_ships`).
        let fairways = self.fairways();
        for (k, r) in routes.iter_mut().enumerate() {
            let kind = match pair_ends.get(k) {
                None => ShipKind::Freighter,
                Some(&(i, j)) if terminals[i].kind.car_deck() > 0 && terminals[j].kind.car_deck() > 0 => ShipKind::CarFerry,
                Some(_) => ShipKind::Ferry,
            };
            if let Some(r) = r {
                *r = fairways.keep(r, kind.hull());
            }
        }
        for (_, r) in routes_out.iter_mut().flatten() {
            *r = fairways.keep(r, ShipKind::Ferry.hull());
        }
        let mut lines = Vec::new();
        let sight = sight_of(&self.landscape);
        for (k, &(i, j)) in pair_ends.iter().enumerate() {
            let Some(path) = routes[k].clone().filter(|r| r.len() >= 2) else { continue };
            let (a, b) = (terminals[i], terminals[j]);
            let (Some(ab), Some(bb)) = (a.building, b.building) else { continue };
            let to = LineEnd::Terminal(bb);
            lines.push(WaterLine { kind: LineKind::Ferry, from: ab, to, path, running: a.works() && b.works(), color: 0, sight });
        }
        for (k, t) in terminals.iter().filter(|p| !p.remote.is_empty()).enumerate() {
            let Some(b) = t.building else { continue };
            for (n, town) in t.remote.iter().enumerate() {
                let Some((_, path)) = routes_out[k].iter().find(|(e, _)| *e == town.edge) else { continue };
                let to = LineEnd::Town(n as u8);
                lines.push(WaterLine { kind: LineKind::Ferry, from: b, to, path: path.clone(), running: t.works(), color: 0, sight });
            }
        }
        for (k, p) in shipping.iter().enumerate() {
            let Some(b) = p.building else { continue };
            let Some(path) = routes[pair_ends.len() + k].clone().filter(|r| r.len() >= 2) else { continue };
            lines.push(WaterLine { kind: LineKind::Freight, from: b, to: LineEnd::Elsewhere, path, running: p.works(), color: 0, sight });
        }
        // Ferry routes take the colours in turn, so no two in a small
        // network share one (the order is the docks', so it is steady).
        for (k, l) in lines.iter_mut().filter(|l| l.kind == LineKind::Ferry).enumerate() {
            l.color = k as u8;
        }
        // [sweep-sim] Routes from one dock along the same water (two towns
        // off the same edge) side by side, not one band over the other.
        let n = lines.len();
        let mut done = vec![false; n];
        for i in 0..n {
            if done[i] {
                continue;
            }
            let group: Vec<usize> = (i..n).filter(|&j| !done[j] && lines[j].from == lines[i].from && lines[j].path == lines[i].path).collect();
            for &j in &group {
                done[j] = true;
            }
            if group.len() < 2 {
                continue;
            }
            let mid = (group.len() - 1) as f32 * 0.5;
            for (k, &j) in group.iter().enumerate() {
                let off = (k as f32 - mid) * SHARED_BAND_GAP;
                lines[j].path = eased_offset(&lines[j].path, off);
            }
        }
        WaterNet { lines }
    }

    /// [ferry-routes] A line's far end, seen from `b`, by name.
    pub fn line_end_name(&self, b: BuildingId, end: LineEnd) -> String {
        match end {
            LineEnd::Terminal(t) => self.buildings.get(t).map_or_else(|| "a terminal".to_string(), |x| x.name.clone()),
            LineEnd::Town(k) => self.ferry_town_name(b, k),
            LineEnd::Elsewhere => "the open sea".to_string(),
        }
    }

    /// [ferry-routes] The next tick at or after `t` inside the ferries'
    /// service hours.
    fn in_service(t: u64) -> u64 {
        let m = t % 1440;
        let day = t - m;
        if m < ports::FERRY_SERVICE_START as u64 {
            day + ports::FERRY_SERVICE_START as u64
        } else if m >= ports::FERRY_SERVICE_END as u64 {
            day + 1440 + ports::FERRY_SERVICE_START as u64
        } else {
            t
        }
    }

    /// [ferry-routes] The next `turns` sailings from ferry terminal `b`, as
    /// `dispatch_ships` would pick them: (departure tick, where to).
    /// [r18-ferries] The first as the queues stand now: called to a busy
    /// crossing, sooner for a crowd (an extra sailing) or at once for an
    /// emergency unit in the lanes (`sailing_gap`, `called_to`).
    fn ferry_rotation(&self, net: &WaterNet, b: BuildingId, turns: u32) -> Vec<(u64, LineEnd, Sailing)> {
        let Some((pid, port)) = self.ports.ports.iter().find(|(_, p)| p.building == Some(b)) else { return Vec::new() };
        // [sweep-sim] As `dispatch_ships` picks: a terminal's boats sail
        // (empty) even before people can reach it, to any terminal that sails.
        if !port.kind.is_ferry() || !port.sails() || self.buildings.get(b).is_none_or(|x| x.is_derelict()) {
            return Vec::new();
        }
        let others: Vec<BuildingId> = self.ports.ports.iter().filter(|(oid, o)| *oid != pid && o.kind.is_ferry() && o.sails()).filter_map(|(_, o)| o.building).collect();
        let has = |to: LineEnd| net.find(b, to).is_some();
        let free = self.ferry_free_at(b);
        // [r4-timetable] On the terminal's own timetable when it has one.
        let open = |t: u64| if port.timetable.is_some() { port.schedule().next_running(t, crate::timetable::Kind::Ferry) } else { Self::in_service(t) };
        let gap = |t: u64| port.ferry_headway_at((t % 1440) as u32).unwrap_or(ports::FERRY_HEADWAY);
        let mut t = Self::dispatch_tick(open((port.last_sailing + gap(port.last_sailing)).max(self.clock.tick).max(free)));
        // [r18-ferries] The next boat as the queues stand now.
        let queues = self.ferry_demand();
        let now = self.clock.tick;
        let mut why = Sailing::Turn;
        if self.unit_in_lanes(b).is_some() {
            t = Self::dispatch_tick(now.max(free));
            why = Sailing::Emergency;
        } else if let Some((g, h)) = self.sailing_gap(port, b, (now % 1440) as u32, &queues).filter(|(g, h)| g < h) {
            let soon = Self::dispatch_tick(open((port.last_sailing + g).max(now).max(free)));
            if soon < t {
                t = soon;
                why = Sailing::Extra;
            }
            let _ = h;
        }
        let m0 = (t % 1440) as u32;
        let closing = port.ferry_headway_at(m0).is_some() && port.ferry_headway_at((m0 + super::islands::LAST_SWEEP) % 1440).is_none();
        let called = self.called_to(b, &others, &queues, closing).map(LineEnd::Terminal).filter(|&e| has(e));
        let mut out = Vec::new();
        for k in 0..turns {
            let turn = port.sailings as usize + k as usize;
            // [ferry-islands] As `dispatch_ships` takes turns.
            let remote_turn = self.remote_turn(port, others.is_empty(), turn, (t % 1440) as u32);
            let mut dest = None;
            if k == 0 && called.is_some() {
                dest = called;
                if why == Sailing::Turn {
                    why = Sailing::Called;
                }
            }
            if remote_turn && dest.is_none() {
                let n = (turn / 2) % port.remote.len();
                dest = Some(LineEnd::Town(n as u8)).filter(|&e| has(e));
            }
            if dest.is_none() {
                let start = turn / 2;
                dest = (0..others.len()).map(|i| LineEnd::Terminal(others[(start + i) % others.len()])).find(|&e| has(e));
            }
            // [r42-transit] (As `dispatch_ships`.)
            if dest.is_none() && !port.remote.is_empty() {
                dest = Some(LineEnd::Town(((turn / 2) % port.remote.len()) as u8)).filter(|&e| has(e));
            }
            if let Some(d) = dest {
                out.push((t, d, if k == 0 { why } else { Sailing::Turn }));
            }
            t = Self::dispatch_tick(open(t + gap(t)));
        }
        out
    }

    /// [sweep-sim] Ships are sent on ticks ending in 3 (`step_ships`): the
    /// first such tick at or after `t`.
    fn dispatch_tick(t: u64) -> u64 {
        t + (13 - t % 10) % 10
    }

    /// [sweep-sim] Ticks until `s` has sailed its path out: its dwell now,
    /// the water left (hurried past the map edge on a run off it), the
    /// dwell at the far berth if it is not there yet, and on a run off the
    /// map the unloading at home.
    fn ship_ticks_left(land: &crate::landscape::Landscape, s: &Ship) -> u64 {
        let speed = s.speed.max(0.01);
        let mut ticks = s.dwell as f32;
        if s.home {
            return ticks as u64 + 1;
        }
        ticks += Self::sailing_ticks(land, &s.path, s.s, speed, s.remote.is_some());
        if !s.docked {
            ticks += s.kind.ferry_dwell() as f32;
        }
        if s.remote.is_some() {
            ticks += ports::FERRY_UNLOAD as f32;
        }
        ticks.ceil() as u64 + 1
    }

    /// Ticks a ship making `speed` meters a tick takes along `path` from `s`
    /// on, on a run off the map (`away`) hurried past the map edge. Walked in
    /// steps, counting the hurried stretches.
    pub(in crate::world) fn sailing_ticks(land: &crate::landscape::Landscape, path: &[Vec2], s: f32, speed: f32, away: bool) -> f32 {
        const STEP: f32 = 60.0;
        let total = crate::geom::path_length(path);
        let (mut x, mut ticks) = (s, 0.0);
        while x < total {
            let d = STEP.min(total - x);
            let off = away && land.beyond_map_edge(crate::geom::point_along(path, x + d * 0.5).0, 400.0);
            ticks += d / (speed * if off { ports::OFF_MAP_SPEEDUP } else { 1.0 });
            x += d;
        }
        ticks
    }

    /// [sweep-sim] The first tick terminal `b` could send a boat as its
    /// ferries stand now: none at its pier (one boarding there leaves after
    /// its dwell; one coming in is in until it is done) and fewer than
    /// its fleet (`ferry_fleet`) out (else the first one home).
    pub fn ferry_free_at(&self, b: BuildingId) -> u64 {
        let now = self.clock.tick;
        let Some(port) = self.ports.port_of(b) else { return now };
        let mine: Vec<&Ship> = self.ports.ships.values().filter(|s| s.port == b && s.kind.is_ferry()).collect();
        let mut free = now;
        for s in &mine {
            if s.pose().0.distance(port.berth) >= 40.0 {
                continue;
            }
            let clear = if !s.docked && !s.home && s.s < 40.0 {
                // Boarding at its own pier: the dwell, then out past 40 m.
                now + s.dwell as u64 + ((40.0 - s.s).max(0.0) / s.speed.max(0.01)).ceil() as u64 + 1
            } else {
                now + Self::ship_ticks_left(&self.landscape, s)
            };
            free = free.max(clear);
        }
        if mine.len() >= self.ferry_fleet(b) {
            let first_home = mine.iter().map(|s| now + Self::ship_ticks_left(&self.landscape, s)).min().unwrap_or(now);
            free = free.max(first_home);
        }
        free
    }

    /// [ferry-routes] Every line calling at dock `b`, with its boats,
    /// headway, next departure and riders today.
    pub fn line_infos(&self, net: &WaterNet, b: BuildingId) -> Vec<LineInfo> {
        let mine = self.ferry_rotation(net, b, ROTATION_TURNS);
        let port = self.ports.port_of(b);
        net.at(b)
            .into_iter()
            .map(|i| {
                let l = &net.lines[i];
                let end = l.other_end(b);
                let vis = l.visible();
                let end_at = match end {
                    LineEnd::Terminal(t) => self.ports.port_of(t).map_or(Vec2::ZERO, |p| p.berth),
                    _ => vis.last().copied().unwrap_or(Vec2::ZERO),
                };
                let ships: Vec<ShipId> = self.ports.ships.iter().filter(|(_, s)| l.carries(s)).map(|(id, _)| id).collect();
                let (headway, next, passengers_today) = match l.kind {
                    LineKind::Freight => {
                        let last = port.map_or(0, |p| p.last_sailing);
                        let waiting = self.ports.inbound.iter().any(|(p, _)| *p == b);
                        let due = last + if waiting { ports::FREIGHT_HEADWAY } else { ports::FREIGHT_HEADWAY * 2 };
                        (l.running.then_some(ports::FREIGHT_HEADWAY), l.running.then(|| (due.max(self.clock.tick), Sailing::Turn)), 0)
                    }
                    LineKind::Ferry => {
                        // Boats a minute the rotation puts on the line, from
                        // this end and (between two terminals) from the other,
                        // over the hours they sail. [r42-transit] At each
                        // terminal's own headway (it was reckoned at 90 minutes
                        // whatever the timetable said).
                        let rate = |x: BuildingId, turns: &[(u64, LineEnd, Sailing)], to: LineEnd| {
                            let Some(h) = self.ports.port_of(x).map(|p| p.schedule().value_at((turns.first().map_or(self.clock.tick, |t| t.0) % 1440) as u32).unwrap_or(ports::FERRY_HEADWAY as u32)) else { return 0.0 };
                            turns.iter().filter(|(_, d, _)| *d == to).count() as f32 / turns.len().max(1) as f32 / h.max(1) as f32
                        };
                        let mut runs = rate(b, &mine, end);
                        if let LineEnd::Terminal(t) = end {
                            runs += rate(t, &self.ferry_rotation(net, t, ROTATION_TURNS), LineEnd::Terminal(b));
                        }
                        let headway = (runs > 0.0).then(|| (1.0 / runs).round() as u64);
                        let next = mine.iter().find(|(_, d, _)| *d == end).map(|(t, _, w)| (*t, *w));
                        let riders = self
                            .ports
                            .line_riders
                            .iter()
                            .filter(|r| match end {
                                LineEnd::Terminal(t) => (r.from == b && r.to == Some(t)) || (r.from == t && r.to == Some(b)),
                                LineEnd::Town(k) => r.from == b && r.town == Some(k),
                                LineEnd::Elsewhere => false,
                            })
                            .map(|r| r.riders)
                            .sum();
                        (headway, next, riders)
                    }
                };
                // [r18-ferries] Who is waiting for this crossing here now.
                let (waiting, cars_waiting) = match end {
                    LineEnd::Terminal(t) => (self.pier_queues().get(&(b, t)).copied().unwrap_or(0), self.ports.car_queue.iter().filter(|q| q.at == b && q.to == t && !q.aboard).count() as u32),
                    _ => (0, 0),
                };
                LineInfo { line: i, kind: l.kind, end, end_name: self.line_end_name(b, end), end_at, running: l.running, ships, headway, next_departure: next.map(|n| n.0), next_why: next.map_or(Sailing::Turn, |n| n.1), waiting, cars_waiting, passengers_today, length: crate::geom::path_length(&vis) }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(path: Vec<Vec2>) -> WaterLine {
        WaterLine { kind: LineKind::Ferry, from: BuildingId::default(), to: LineEnd::Elsewhere, path, running: true, color: 0, sight: (Vec2::splat(-VISIBLE_HALF), Vec2::splat(VISIBLE_HALF)) }
    }

    #[test]
    fn a_route_off_the_map_is_cut_where_it_leaves_sight() {
        let l = line(vec![Vec2::new(0.0, 0.0), Vec2::new(1000.0, 0.0), Vec2::new(5000.0, 0.0), Vec2::new(5000.0, 100.0)]);
        let v = l.visible();
        assert_eq!(v.len(), 3);
        assert!((v[2].x - VISIBLE_HALF).abs() < 1.0, "{v:?}");
        let inside = line(vec![Vec2::ZERO, Vec2::new(10.0, 0.0)]);
        assert_eq!(inside.visible().len(), 2);
    }

    #[test]
    fn two_terminals_on_a_river_share_a_route_and_each_runs_off_the_map() {
        use crate::landscape::{LandscapeParams, LandscapePreset};
        let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..WorldConfig::default() });
        w.economy.treasury = 500_000.0;
        let r = &w.landscape.rivers[0];
        let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
        let (seg, _, _) = r.nearest(p);
        let flow = r.flow(seg);
        let n = Vec2::new(-flow.y, flow.x);
        let width = r.width;
        let mut built = Vec::new();
        for (side, along) in [(1.0, 0.0), (-1.0, 120.0), (1.0, 260.0), (-1.0, -200.0)] {
            if let Ok(b) = w.place_port(PortKind::FerryTerminal, p + n * side * (width * 0.5 + 20.0) + flow * along) {
                built.push(b);
            }
            if built.len() == 2 {
                break;
            }
        }
        assert_eq!(built.len(), 2, "two terminals on the river");
        let sig = w.water_net_signature();
        let net = w.water_net();
        let between: Vec<&WaterLine> = net.lines.iter().filter(|l| l.serves(built[0]) && l.serves(built[1])).collect();
        assert_eq!(between.len(), 1, "one route between the two: {:?}", net.lines.iter().map(|l| (l.from, l.to)).collect::<Vec<_>>());
        assert!(between[0].path.len() >= 2);
        for &b in &built {
            let towns = w.ferry_towns(b).len();
            assert_eq!(net.at(b).len(), 1 + towns, "the other terminal and its towns off the map");
            let infos = w.line_infos(&net, b);
            assert_eq!(infos.len(), 1 + towns);
            assert!(infos.iter().any(|i| i.end_name == w.buildings[if b == built[0] { built[1] } else { built[0] }].name));
        }
        // Nothing changed, nothing to rebuild; a dock gone changes it.
        assert_eq!(w.water_net_signature(), sig);
        let pid = w.ports.ports.iter().find(|(_, x)| x.building == Some(built[1])).unwrap().0;
        w.ports.ports.remove(pid);
        assert_ne!(w.water_net_signature(), sig);
    }

    /// [sweep-sim] Two routes on one water path are drawn side by side,
    /// still leaving from the pier.
    #[test]
    fn a_shared_path_is_eased_apart_from_the_pier() {
        let path = vec![Vec2::ZERO, Vec2::new(100.0, 0.0), Vec2::new(1000.0, 0.0)];
        let l = eased_offset(&path, 8.0);
        assert!(l[0].distance(path[0]) < 1e-3, "leaves from the pier");
        assert!((l[2].y - 8.0).abs() < 0.01, "a band apart out on the water: {:?}", l[2]);
        let r = eased_offset(&path, -8.0);
        assert!((l[2].y - r[2].y).abs() > 15.0);
    }

    /// [sweep-sim] The next departure waits for the boat at the pier, and
    /// the boat goes when it says.
    #[test]
    fn the_next_departure_follows_the_boats() {
        use crate::landscape::{LandscapeParams, LandscapePreset};
        use crate::mind::IdleMind;
        let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..WorldConfig::default() });
        w.economy.treasury = 500_000.0;
        let r = &w.landscape.rivers[0];
        let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
        let (seg, _, _) = r.nearest(p);
        let flow = r.flow(seg);
        let n = Vec2::new(-flow.y, flow.x);
        let width = r.width;
        let mut built = Vec::new();
        for (side, along) in [(1.0, 0.0), (-1.0, 120.0), (1.0, 260.0), (-1.0, -200.0)] {
            if let Ok(b) = w.place_port(PortKind::FerryTerminal, p + n * side * (width * 0.5 + 20.0) + flow * along) {
                built.push(b);
            }
            if built.len() == 2 {
                break;
            }
        }
        let b = built[0];
        let mut minds = IdleMind;
        let count = |w: &World| w.ports.ships.values().filter(|s| s.port == b && s.kind.is_ferry()).count();
        // Run to a boat boarding at the pier.
        let mut boarding = false;
        for _ in 0..3000 {
            w.tick(&mut minds);
            if let Some(s) = w.ports.ships.values().find(|s| s.port == b && s.kind.is_ferry() && s.dwell > 2 && !s.docked && s.s < 1.0) {
                let dwell = s.dwell as u64;
                assert!(w.ferry_free_at(b) >= w.clock.tick + dwell, "not before the boat at the pier leaves");
                boarding = true;
                break;
            }
        }
        assert!(boarding, "a ferry boarded");
        // The predicted next sailing from here, then watch for it.
        let net = w.water_net();
        let predicted = w.line_infos(&net, b).iter().filter(|i| i.kind == LineKind::Ferry).filter_map(|i| i.next_departure).min().expect("a next departure");
        let before = count(&w);
        let mut sailed = None;
        let mut last = before;
        for _ in 0..1500 {
            w.tick(&mut minds);
            let c = count(&w);
            if c > last {
                sailed = Some(w.clock.tick);
                break;
            }
            last = c;
        }
        let sailed = sailed.expect("another boat sailed");
        assert!(sailed + 1 >= predicted && sailed <= predicted + 10, "predicted {predicted}, sailed {sailed}");
    }

    #[test]
    fn ships_sail_round_islands_not_over_them() {
        use crate::landscape::{Landscape, LandscapeParams, LandscapePreset, LAND_HALF};
        let mut checked = 0;
        for seed in 1..6 {
            let land = Landscape::generate(&LandscapeParams::preset(LandscapePreset::Islands, seed));
            let Some(sea) = land.sea.as_ref() else { continue };
            for island in &sea.islands {
                let c = island.iter().copied().sum::<Vec2>() / island.len() as f32;
                let r = island.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
                let (a, b) = (c + Vec2::new(r + 60.0, 0.0), c - Vec2::new(r + 60.0, 0.0));
                if !land.is_water(a) || !land.is_water(b) || a.x.abs().max(a.y.abs()) > LAND_HALF || b.x.abs().max(b.y.abs()) > LAND_HALF {
                    continue;
                }
                let way = land.sea_way(a, b);
                assert_eq!((way[0], *way.last().unwrap()), (a, b));
                for w in way.windows(2) {
                    let n = (w[0].distance(w[1]) / 5.0).ceil() as usize;
                    for k in 0..=n {
                        let p = w[0].lerp(w[1], k as f32 / n as f32);
                        assert!(land.is_water(p) || p.x.abs().max(p.y.abs()) > LAND_HALF, "seed {seed}: the way from {a} to {b} crosses land at {p}");
                    }
                }
                checked += 1;
            }
        }
        assert!(checked > 0, "some island to sail round");
    }

    #[test]
    fn service_hours_wrap_to_the_next_morning() {
        let six = ports::FERRY_SERVICE_START as u64;
        assert_eq!(World::in_service(60), six);
        assert_eq!(World::in_service(12 * 60), 12 * 60);
        assert_eq!(World::in_service(23 * 60), 1440 + six);
    }
}
