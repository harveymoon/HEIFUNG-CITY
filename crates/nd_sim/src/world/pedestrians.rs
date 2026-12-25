//! [pedestrians] Walkers on the move: along the path's right-hand side,
//! keeping their distance, waiting at the kerb for the walk light or a gap,
//! crossing (or jaywalking), and what happens when a car does not stop.
//! The rules are in `crate::pedestrians`; the lane side (walk lights,
//! drivers giving way) in `traffic/crosswalk.rs`.
//!
//! Every tick `step_citizens` calls `feet_begin`, then `step_walker` for each
//! walker, then `feet_end`, which hands the crossings in use and the walk
//! calls to the traffic model for its next step. Decisions draw from
//! `hash01`, never the world's random stream.

use super::*;
use crate::citizens::{driver_traits, DRUNK};
use crate::crossing_rule::{self as rule, Control, Crosser};
use crate::pedestrians::{ButtonLight, DangerMark, PedCause, hash01, jaywalk_chance, CrossingInfo, PedIncident, Walker, KEEP_INCIDENTS, KEEP_SPREAD, KERB_MARGIN, OPEN_ROOM, PACE, PERSONAL_SPACE, SIDESTEP_MAX, HURT_SPEED};
use crate::standing::Stride;
use crate::traffic::{Hold, LaneId};
use crate::walk::{CrossingKind, Hand, Manner, CROSSWALK_HALF};
use std::collections::BTreeMap;
use crate::hash::FastMap;

/// Depth of a crossing's hold along a lane.
const HOLD_DEPTH: f32 = CROSSWALK_HALF * 2.0 + 0.6;
/// [services] Walkers on a crossing with lights and sirens coming hurry clear
/// at this many times their pace.
const SIREN_HURRY: f32 = 2.5;
/// [walk-crossings] A jaywalker waiting this many ticks at the kerb for a
/// gap in the traffic gives up and goes round by a crossing.
const JAY_GIVE_UP: u64 = 5;
/// [r45-crowd] The way over a crossing starts this far either side of its
/// middle line: nobody walks to the very middle first.
const MOUTH_HALF: f32 = CROSSWALK_HALF + 0.1;
/// [r45-crowd] Whoever stands further from the crossing than this share of a
/// tick's walk moves up first.
const MOVE_UP: f32 = 0.9;
/// [r45-crowd] A place further from the crossing than this is a full corner:
/// another way over that is no longer, if there is one.
const FULL_CORNER: f32 = 5.0;
/// [r45-crowd] Within this of the start of its way a walker sets off from
/// where they stand, not by way of that point (a door).
const SET_OFF_WITHIN: f32 = 3.0;
/// [r45-crowd] How far to the side of a leg another way may matter to
/// someone on it (`World::leg_is_plain`), meters.
pub(super) const PLAIN_REACH: f32 = 14.0;
/// [r45-crowd] People step out past the end of a car that stands on a
/// crossing over this width, meters.
const AROUND_A_CAR: f32 = 1.6;
/// [r45-crowd] A place at a curb may be this many ticks' walk away.
pub(super) const STEP_TO_PLACE: f32 = 1.4;

/// [r18-motion] A rider as it was at the start of the tick (`Feet::bikes`).
#[derive(Clone, Copy)]
pub(super) struct BikeSnap {
    pub id: CitizenId,
    pub level: f32,
    pub place: u16,
    pub pos: Vec2,
    /// The way it rode last tick (zero waiting at a stop).
    pub moved: Vec2,
}

/// [r45-crowd] The same rider as whoever comes up behind it meets it
/// (`Feet::riding`): whether it has ridden this tick already, and where it is
/// now (`Feet::rode`; until then where it was), in which place abreast (a
/// place that changes only on its own ride; None: off on another trip since,
/// `World::rider_slot` tells).
#[derive(Clone, Copy)]
pub(super) struct RiderNow {
    pub was: BikeSnap,
    pub ridden: bool,
    pub now: Vec2,
    pub slot: Option<u8>,
}

/// Scratch for one tick of walking.
pub(super) struct Feet {
    /// Those near the walker looked at (`Room::way_past`), kept for its room.
    pub(super) beside: crate::standing::Beside,
    /// [r45-crowd] How many set off from one point this tick (a station's
    /// door): each a place further from it.
    set_off: FastMap<[u32; 2], usize>,
    /// [r45-crowd] Whoever may be standing outdoors once everybody has moved
    /// (`World::step_standing`).
    pub(super) may_stand: Vec<CitizenId>,
    /// [r45-crowd] The way a rider rode this tick (`World::step_rider`), kept
    /// for its room.
    pub(super) trail: Vec<(Vec2, usize)>,
    /// And what each leg of it is like (`World::ride_leg`).
    pub(super) legs: Vec<crate::pedestrians::RideLeg>,
    /// The city as the legs are looked up in it (`Rider::leg_of`): the walk
    /// graph, the streets and what is parked in them.
    pub(super) city: u64,
    /// [r45-crowd] The places in the road kept for riders who wait beside it
    /// to get in (`World::places_to_get_in`).
    pub(super) let_in: FastMap<CitizenId, (Vec2, Vec2)>,
    /// [r45-crowd] The cars on the road, for the riders among them.
    pub(super) cars: super::beside_cars::CarBodies,
    /// [cyclists] Riders stopped at a light or for a walker.
    pub(super) riders_waiting: u32,
    /// [r14-photofix] Riders by `BIKE_CELL` grid cell of where they were
    /// at the start of the tick, for the following gap (`step_rider`).
    /// [r18-bikes] With the height each rides at (`World::rider_level`)
    /// and its place in a queue at a stop (0: none; 1 waiting at the stop
    /// itself, n+1 behind the nth).
    /// [r18-motion] And where it stood at the start of the tick and how far
    /// it rode the tick before (`BikeSnap`), for the gap to be kept to
    /// where the rider ahead will be, whichever of the two moves first.
    pub(super) bikes: crate::standing::Lists<BikeSnap, { BIKE_CELL as i32 }>,
    /// The crossings about the way ridden (`World::rider_stop`), kept for
    /// their room.
    pub(super) crossings: Vec<u32>,
    /// [r45-crowd] The same riders by where each is now. (On the way ridden
    /// this tick, 20 m by 2, `World::room_ahead` looks for the next one: it
    /// went through the riders in 60 by 60 m.)
    pub(super) riding: crate::standing::Lists<RiderNow, 10>,
    /// [r27-crossings] Places past a junction taken this tick by riders
    /// riding in (`World::claim_room`): by node, way out (`exit_arm`)
    /// and place abreast.
    pub(super) box_claims: FastMap<(u32, u8, u8), u16>,
    /// [r29-cycling] Riders waiting at a stop line for room past a junction
    /// at the start of the tick (`Rider::box_wait`), by node and way out of
    /// the way out (when each began to wait, oldest first), and how many of
    /// them went in this tick: they go in first when room opens.
    pub(super) box_waiters: FastMap<(u32, u8), (Vec<u64>, u16)>,
    /// [r29-cycling] Each of those riders' way out (as in `box_waiters`) and
    /// place among them (`riders::box_rank`: the heads of queues first, then
    /// the longest waiting; [r29 box fairness] each rider's place in its own
    /// queue, `Rider::box_rank`, so the heads of all approaches go by wait).
    /// [third fix pass] Read from here, not from
    /// `Rider::box_wait`, which each rider clears as it starts its tick: a
    /// wait for room that is no longer the rider's stop (its light turned
    /// red, it went another way) held places past the junction for it, and
    /// the riders with the green stood behind riders waiting at a red.
    pub(super) box_rank: FastMap<CitizenId, ((u32, u8), u64)>,
    /// [r18-motion] Riders who have ridden this tick already
    /// (`Feet::rode`): true; the others in `bikes` false. With the place of
    /// each in `riding`.
    riders: slotmap::SecondaryMap<CitizenId, (bool, u32)>,
    /// [r18-motion] Riders put off this tick until the rider ahead has
    /// ridden (rider, the one ahead), and whether a rider may still be put
    /// off (the last pass rides everyone).
    pub(super) deferred: Vec<(CitizenId, CitizenId)>,
    pub(super) may_defer: bool,
    /// Crossings someone is on, stepping onto, or waiting at (a zebra).
    pub(super) occupied: Vec<(u32, CitizenId)>,
    /// [r29-cycling] Riders going straight on into a junction this tick, by
    /// the crosswalk of the way they come in: drivers from that way turning
    /// right (across their line) give way to them (`World::feet_end`).
    pub(super) straight_on: Vec<u32>,
    /// Walk calls per intersection and approach.
    pub(super) calls: Vec<Vec<bool>>,
    /// [fourth fix pass] Riders a signalled stop line's detector loop sees
    /// this tick (waiting at it, or riding up to it within their look
    /// ahead): rider, (intersection, approach). With the queues standing
    /// behind them (`Pedestrians::held_by`) they are the signals' bike
    /// demand (`PedTraffic::bikes`). They replace the one boolean call a
    /// rider at a red made for its phase, which no green ever stayed on for.
    pub(super) bike_calls: FastMap<CitizenId, (usize, usize)>,
    /// [r29-cycling] Riders let into a junction this tick by a safety net
    /// of don't-block-the-box (rider, the ring breaker rather than the last
    /// resort): counted once each in `Pedestrians::box_ring_total` and
    /// `box_starve_total`.
    /// [fourth fix pass] With the junction's node, for the count by node.
    pub(super) box_nets: Vec<(CitizenId, bool, u32)>,
    waiting: u32,
    /// [tools] Push-button crossings someone pressed the button of.
    pub(super) presses: Vec<u32>,
}

/// What `all` has under `id`, asked for by one id after another, the lowest
/// first: `all` goes along with them.
fn going_along<'a, T>(all: &mut std::iter::Peekable<std::collections::btree_map::Iter<'a, CitizenId, T>>, id: CitizenId) -> Option<&'a T> {
    while all.next_if(|x| *x.0 < id).is_some() {}
    all.next_if(|x| *x.0 == id).map(|x| x.1)
}

impl Feet {
    /// The riders who were in cell `at` (`bike_cell`) at the tick's start.
    pub(super) fn bikes_at(&self, at: (i32, i32)) -> impl Iterator<Item = &BikeSnap> {
        self.bikes.list(at).filter(move |s| bike_cell(s.pos) == at)
    }

    /// [r44-tick] Rider `id` has ridden this tick, to `to`, and is in place
    /// `slot` abreast.
    pub(super) fn rode(&mut self, id: CitizenId, to: Vec2, slot: Option<u8>) {
        let Some((done, k)) = self.riders.get_mut(id) else {
            // Set off this tick: in nobody's snapshot.
            self.riders.insert(id, (true, u32::MAX));
            return;
        };
        *done = true;
        if let Some(r) = self.riding.get_mut(*k) {
            let from = std::mem::replace(&mut r.now, to);
            (r.ridden, r.slot) = (true, slot);
            self.riding.moved(*k, from, to);
        }
    }

    /// [r45-crowd] Rider `id` as it was at the start of the tick.
    pub(super) fn was(&self, id: CitizenId) -> Option<&BikeSnap> {
        self.riding.get(self.riders.get(id)?.1).map(|r| &r.was)
    }

    /// [r44-tick] Rider `id`, who has ridden this tick, stands at `at` now:
    /// arrived, and perhaps off on the next trip from another spot.
    pub(super) fn moved_to(&mut self, id: CitizenId, at: Vec2) {
        if self.has_ridden(id) {
            self.rode(id, at, None);
        }
    }

    pub(super) fn has_ridden(&self, id: CitizenId) -> bool {
        self.riders.get(id).is_some_and(|r| r.0)
    }
}

/// [r27-crossings] What someone at crossing `cr` sees of the traffic, for
/// the one crossing rule (`crossing_rule::Traffic`).
struct AtCrossing<'a> {
    w: &'a World,
    cr: u32,
}

impl rule::Traffic for AtCrossing<'_> {
    fn gap_s(&self) -> f32 {
        self.w.crossing_gap(self.cr, rule::MOVING_MPS)
    }
    fn driver_standing(&self, secs: f32) -> bool {
        self.w.driver_waiting(self.cr, secs)
    }
    fn driver_held_by_it(&self, secs: f32) -> bool {
        self.w.driver_held_by_crossing_for(self.cr, secs)
    }
    fn onto_shut_track(&self) -> bool {
        // [r40-crossing] Its line, either way over, entering a shut
        // crossing's band (`World::rail_stop`).
        let Some(c) = self.w.walk.crossings.get(self.cr as usize) else { return false };
        let (Some(a), Some(b)) = (self.w.walk.nodes.get(c.a as usize), self.w.walk.nodes.get(c.b as usize)) else { return false };
        self.w.rail_stop(a.pos, b.pos).is_some() || self.w.rail_stop(b.pos, a.pos).is_some()
    }
}

/// [r14-photofix] The grid riders are looked up in for the following gap:
/// a cell is a little more than a tick's ride.
pub(super) const BIKE_CELL: f32 = 20.0;

pub(super) fn bike_cell(p: Vec2) -> (i32, i32) {
    ((p.x / BIKE_CELL).floor() as i32, (p.y / BIKE_CELL).floor() as i32)
}

fn path_key(path: &[Vec2]) -> (usize, u32, u32) {
    let first = path.first().map_or(0, |p| p.x.to_bits() ^ p.y.to_bits().rotate_left(16));
    let last = path.last().map_or(0, |p| p.x.to_bits() ^ p.y.to_bits().rotate_left(16));
    (path.len(), first, last)
}

/// Where the leg ending at path index `idx` starts.
fn leg_start_of(path: &[Vec2], idx: usize, base: Vec2) -> Vec2 {
    if idx > 0 { path[idx - 1] } else { base }
}

/// [r45-crowd] From a place at a crossing's end `curb` to where someone steps
/// onto it (its `MOUTH_HALF` either side of the line to `far`): how far that
/// is, how far to the right of the line they walk over, and how far along it
/// they are when they start.
fn to_the_mouth(at: Vec2, curb: Vec2, far: Vec2) -> (f32, f32, f32) {
    let u = (far - curb).normalize_or_zero();
    let rel = at - curb;
    let (along, across) = (rel.dot(u), rel.dot(Vec2::new(-u.y, u.x)));
    let side = across.clamp(-MOUTH_HALF, MOUTH_HALF);
    ((across - side).hypot(along.min(0.0)), side, along.max(0.0))
}

/// How far to the right of a way's middle someone likes to walk, meters...
pub(super) fn keep_of(seed: u64) -> f32 {
    KEEP_SPREAD.0 + (KEEP_SPREAD.1 - KEEP_SPREAD.0) * hash01(seed, 0x5eed, 1)
}

/// ... and do, on a leg with `room` to the left (-) and right of it: further
/// out where it is wide. ([r45-crowd] In their place in a group side by side,
/// `Walker::abreast`: all of it where there is room, else as near as may be.)
pub(super) fn keep_right(keep: f32, (place, half): (f32, f32), (lo, hi): (f32, f32)) -> f32 {
    if hi - lo < 0.4 {
        return (lo + hi) * 0.5;
    }
    let (lo, hi) = (lo + 0.2, hi - 0.2);
    let middle = if hi - lo > 2.0 * half { (if hi - lo > 3.6 { keep * 1.8 } else { keep }).clamp(lo + half, hi - half) } else { (lo + hi) * 0.5 };
    (middle + place).clamp(lo, hi)
}

/// [r45-crowd] The side of the street someone (or some household) likes to
/// walk on.
pub(super) fn hand_by(key: u64) -> Hand {
    if crate::hash::finish(key ^ 0x51DE_0F57) & 1 == 0 { Hand::Right } else { Hand::Left }
}

fn walking(c: &Citizen) -> bool {
    c.mode == TravelMode::Walk && matches!(c.activity, Activity::Traveling { .. })
}

/// [r44-tick] Further than this from every street's middle nobody is on a
/// street or its sidewalk, m (no street is half as wide).
const STREET_REACH: f32 = 60.0;

impl World {
    /// [r18-motion] The riders put off until the one ahead had ridden
    /// (`Feet::deferred`), front of each column first; a second pass for
    /// those put off again, then everyone left rides as things stand.
    pub(super) fn ride_deferred(&mut self, feet: &mut Feet) {
        let mut pass = 0;
        while !feet.deferred.is_empty() {
            let mut list = std::mem::take(&mut feet.deferred);
            let lead: FastMap<CitizenId, CitizenId> = list.iter().copied().collect();
            let depth = |mut id: CitizenId| {
                let mut d = 0usize;
                while let Some(&l) = lead.get(&id) {
                    d += 1;
                    id = l;
                    if d > lead.len() {
                        break;
                    }
                }
                d
            };
            list.sort_by_cached_key(|&(id, _)| (depth(id), id));
            feet.may_defer = pass < 2;
            for (id, _) in list {
                self.see_sent_off(feet);
                let riding = self.citizens.get(id).is_some_and(|c| c.mode == TravelMode::Bike && matches!(c.activity, Activity::Traveling { .. }));
                if riding && self.step_rider(id, feet) {
                    self.arrive(id);
                    feet.may_stand.push(id);
                    if let Some(c) = self.citizens.get(id) {
                        feet.moved_to(id, c.pos);
                    }
                }
            }
            pass += 1;
        }
        feet.may_defer = true;
    }

    /// [r44-tick] Those who set off on the turn just over: a friend taken
    /// along may have ridden in this tick already and stands elsewhere now.
    pub(super) fn see_sent_off(&mut self, feet: &mut Feet) {
        for id in std::mem::take(&mut self.peds.sent_off) {
            if let Some(c) = self.citizens.get(id) {
                feet.moved_to(id, c.pos);
            }
        }
    }

    /// Before the walkers move: the day's counts, crossings matched to the
    /// lane network, last tick's conflicts, and the spatial grid.
    pub(super) fn feet_begin(&mut self) -> Feet {
        crate::prof_scope!("feet_begin");
        if self.clock.minute_of_day() == 0 {
            let p = &mut self.peds;
            p.jaywalkers_today = 0;
            p.near_misses_today = 0;
            p.collisions_today = 0;
            p.red_lights_run_today = 0;
            p.bike_red_give_ways_today = 0;
            let citizens = &self.citizens;
            p.walkers.retain(|id, _| citizens.contains_key(*id));
            p.riders.retain(|id, _| citizens.contains_key(*id));
        }
        self.refresh_crossings();
        self.handle_ped_conflicts();
        self.peds.held_by.clear();
        // [r45-crowd] Who takes up which ground at the tick's start: those
        // who stand (`standing::Room`); the rest once they have moved.
        let mut room = std::mem::take(&mut self.peds.room);
        room.clear();
        let let_in = self.places_to_get_in();
        let mut snaps: Vec<BikeSnap> = Vec::with_capacity(self.peds.riders.len());
        let mut riding = crate::standing::Lists::<RiderNow, 10>::default();
        riding.reserve(self.peds.riders.len());
        let mut riders = slotmap::SecondaryMap::with_capacity(self.citizens.capacity());
        // (All three by id. Looked up one by one they were half of this.)
        let (mut walkers, mut on_bikes) = (self.peds.walkers.iter().peekable(), self.peds.riders.iter().peekable());
        for (id, c) in self.citizens.iter() {
            if walking(c) {
                // (Who came to a curb last tick has a place there: the next to
                // come took it.)
                let w = going_along(&mut walkers, id);
                if c.pos == c.prev_pos || w.is_some_and(|w| w.waiting.is_some()) {
                    room.stand(id, c.pos, w.map_or(c.up, |w| w.over));
                }
            } else if c.mode == TravelMode::Bike && matches!(c.activity, Activity::Traveling { .. }) {
                // A rider waiting at a stop longer than any light keeps
                // one waiting is no queue's head: those behind go round
                // (as they did behind any stopped rider before). [r45-crowd]
                // At the stop itself, not the time it took to get there: in a
                // long queue at a busy light everybody went on past the rest.
                let tick = self.clock.tick;
                let r = going_along(&mut on_bikes, id);
                let queue = r.map_or(0, |r| match r.waiting {
                    Some((_, since)) if tick.saturating_sub(if r.line_since > 0 { r.line_since } else { since }) <= super::riders::QUEUE_HEAD_TICKS => 1,
                    Some(_) => 0,
                    None if r.queue > 0 => r.queue + 1,
                    None => 0,
                });
                let moved = if queue == 1 { Vec2::ZERO } else { c.pos - c.prev_pos };
                let level = self.rider_level(c);
                let (slot, side) = super::riders::place_of(id, r);
                let fwd = Vec2::from_angle(c.heading);
                let at = c.pos + fwd.perp() * side;
                let (over, on_foot, waits) = r.map_or((0.0, false, false), |r| (r.over, r.on_foot.is_some(), r.waiting.is_some()));
                match (c.pos == c.prev_pos || on_foot && waits, on_foot) {
                    (true, true) => match let_in.get(&id) {
                        Some(kept) => room.go_and_keep(id, at, at, over, *kept),
                        None => room.stand(id, at, over),
                    },
                    (true, false) => room.bike(id, at, fwd, at, fwd, over),
                    (false, true) => {}
                    (false, false) => room.bike_yet(id, at, fwd, over),
                }
                let was = BikeSnap { id, level, place: queue, pos: c.pos, moved };
                let k = riding.put(crate::standing::Lists::<RiderNow, 10>::cell(c.pos), RiderNow { was, ridden: false, now: c.pos, slot: Some(slot) });
                riders.insert(id, (false, k));
                snaps.push(was);
            } else if c.stands_outdoors() {
                room.stand(id, c.pos, c.up);
            }
        }
        for (id, t) in self.tourism.tourists.iter() {
            if matches!(t.state, crate::tourism::TouristState::Sightseeing { .. }) {
                room.anyone(crate::standing::visitor(id), t.pos, t.pos, 0.0);
            }
        }
        self.peds.room = room;
        crate::work!("riders_out", snaps.len());
        // (The last first: each cell has them by id then.)
        let mut bikes = crate::standing::Lists::default();
        bikes.reserve(snaps.len());
        for s in snaps.iter().rev() {
            bikes.put(bike_cell(s.pos), *s);
        }
        // [r29-cycling] Only riders still riding wait for room: one whose
        // ride was cut while it waited (off the bike, arrested, rerouted
        // on foot) keeps its `Rider` until the day's sweep, and its stale
        // place held back every rider behind it at that junction.
        let mut box_waiters: FastMap<(u32, u8), (Vec<u64>, u16)> = FastMap::default();
        let mut box_rank: FastMap<CitizenId, ((u32, u8), u64)> = FastMap::default();
        let citizens = &self.citizens;
        for (id, r) in self.peds.riders.iter_mut() {
            if r.box_wait.is_some() && !citizens.get(*id).is_some_and(|c| c.mode == TravelMode::Bike && matches!(c.activity, Activity::Traveling { .. })) {
                r.box_wait = None;
            }
            if let Some(k) = r.box_wait {
                box_waiters.entry(k).or_default().0.push(r.box_rank);
                box_rank.insert(*id, (k, r.box_rank));
            }
        }
        for (v, _) in box_waiters.values_mut() {
            v.sort_unstable();
        }
        let calls = self.traffic.net.intersections.iter().map(|i| vec![false; i.approaches]).collect();
        if self.peds.buttons_key != self.walk.version {
            self.peds.buttons.clear();
            self.peds.buttons_key = self.walk.version;
        }
        // [walk-crossings] The survey counts by crossing index: a new graph
        // starts it afresh.
        if self.peds.uses_key != self.walk.version {
            self.peds.uses.clear();
            self.peds.uses_key = self.walk.version;
        }
        Feet { beside: Default::default(), set_off: FastMap::default(), may_stand: Vec::new(), trail: Vec::new(), legs: Vec::new(), city: self.city_ridden(), let_in, cars: super::beside_cars::CarBodies::of(&self.traffic), riders_waiting: 0, bikes, crossings: Vec::new(), riding, box_claims: FastMap::default(), box_waiters, box_rank, riders, deferred: Vec::new(), may_defer: true, occupied: Vec::new(), straight_on: Vec::new(), calls, bike_calls: FastMap::default(), box_nets: Vec::new(), waiting: 0, presses: Vec::new() }
    }

    /// After the walkers moved: the crossings in use become stop points for
    /// drivers, and the walk calls go to the signals.
    pub(super) fn feet_end(&mut self, feet: Feet) {
        crate::prof_scope!("feet_end");
        let mut occ = feet.occupied;
        occ.sort();
        occ.dedup();
        // [r27-crossings] Harvey (2026-12-04): "dont expect cars to stop
        // for you, the streets are dangerous". On a crosswalk (a zebra, a
        // walk light, a push button) drivers stop for anyone on it (or
        // stepping onto a zebra) on every lane until they are off it, and no
        // longer: someone who has gone off down the street holds nobody
        // (flag 20: a car held 18 s by a cyclist who had ridden away). Off a
        // crosswalk (an unmarked crossing, jaywalking) a driver brakes as
        // hard as it can only for someone in its lane or walking into it
        // within the tick (`crossing_rule::lane_to_person`, measured along
        // the crossing's own line): nobody slows for people at the kerb or
        // about to step out, and a jaywalker carries the risk.
        let mut holds: BTreeMap<LaneId, Vec<Hold>> = BTreeMap::new();
        let mut watch: BTreeMap<LaneId, Vec<Hold>> = BTreeMap::new();
        let mut in_lane: BTreeMap<LaneId, Vec<Hold>> = BTreeMap::new();
        let add = |m: &mut BTreeMap<LaneId, Vec<Hold>>, lane: LaneId, hold: Hold| {
            let v = m.entry(lane).or_default();
            if !v.iter().any(|h| h.crossing == hold.crossing) {
                v.push(hold);
            }
        };
        // How far someone gets before the next look: a tick's walk (a
        // rider crossing as a walker is quicker).
        let walk_tick_m = self.config.walk_speed;
        for &(cr, pid) in &occ {
            let (Some(crossing), Some(info), Some(c)) = (self.walk.crossings.get(cr as usize), self.peds.crossings.get(cr as usize), self.citizens.get(pid)) else { continue };
            let marked = crossing.marked();
            let step_m = if c.mode == TravelMode::Bike { self.config.bike_speed } else { walk_tick_m };
            let (Some(na), Some(nb)) = (self.walk.nodes.get(crossing.a as usize), self.walk.nodes.get(crossing.b as usize)) else { continue };
            let (pa, pb) = (na.pos, nb.pos);
            // Heading for b or a: the way they face over it (a walker faces
            // the leg it walks, or the street from the kerb; a rider its
            // ride), or, facing along the street, the end further from them.
            // Not the way they moved last tick: a walker coming along the
            // pavement onto a crosswalk moved along the street, and one held
            // still on it in a crowd did not move at all (both were taken as
            // going the wrong way, and the lanes still ahead of them went
            // unheld: most of the near misses on crosswalks).
            let len = pa.distance(pb).max(0.1);
            let t = (c.pos - pa).dot(pb - pa) / (len * len);
            let facing = Vec2::from_angle(c.heading).dot((pb - pa) / len);
            let to_b = if facing.abs() > 0.3 { facing > 0.0 } else { t < 0.5 };
            let on_it = (c.pos - pa).perp_dot((pb - pa) / len).abs() <= rule::OFF_CROSSING_M && (-0.05..=1.05).contains(&t);
            for &(lane, s) in &info.lanes {
                let Some(l) = self.traffic.net.lanes.get(lane as usize) else { continue };
                let (lane_at, _) = l.point_at(s + HOLD_DEPTH * 0.5);
                let place = rule::lane_to_person(pa, pb, lane_at, c.pos, to_b, step_m);
                let hold = Hold { s, depth: HOLD_DEPTH, crossing: cr };
                match place {
                    // On a crosswalk drivers wait until it is clear: let go
                    // lane by lane as each walker passed, a car rolled off
                    // into the next one stepping out (near misses on
                    // crosswalks went 16 -> 120 and people hit 0 -> 3 over
                    // two days on Harvey's DC2; held while anyone is on it,
                    // as on main, they are back to main's).
                    rule::LaneToPerson::Clear if marked && on_it => add(&mut holds, lane, hold),
                    rule::LaneToPerson::Clear => continue,
                    rule::LaneToPerson::Ahead if !marked => continue,
                    rule::LaneToPerson::Ahead => add(&mut holds, lane, hold),
                    // Out in the road off a crosswalk, the lane they step
                    // into before the next look is theirs too (a driver
                    // brakes for someone walking into its lane), not the
                    // lanes further on.
                    rule::LaneToPerson::Next => add(if marked { &mut holds } else { &mut watch }, lane, hold),
                    rule::LaneToPerson::In => {
                        add(if marked { &mut holds } else { &mut watch }, lane, hold);
                        add(&mut in_lane, lane, hold);
                    }
                }
            }
        }
        // [r29-cycling] The right hook: a driver turning right gives way to
        // a cyclist going straight on beside it (StVO 9(3)). Its turn waits
        // at the start of the junction while a rider from its own way rides
        // straight on into the junction.
        let mut straight = feet.straight_on;
        straight.sort_unstable();
        straight.dedup();
        for cr in straight {
            let Some((k, ap)) = self.crossing_approach(cr) else { continue };
            let Some(inter) = self.traffic.net.intersections.get(k) else { continue };
            for &(lane, a) in &inter.connectors {
                if a == ap && self.traffic.net.lanes.get(lane as usize).is_some_and(|l| l.turn > 0) {
                    add(&mut holds, lane, Hold { s: 0.0, depth: HOLD_DEPTH, crossing: cr });
                }
            }
        }
        // [tools] Push-button crossings: a press starts the cycle; while
        // the light is red, traffic stops before the crossing whether or
        // not anyone is on it yet.
        let dt = self.config.traffic_seconds_per_tick;
        for &cr in &feet.presses {
            let light = self.peds.buttons.entry(cr).or_default();
            let was = *light;
            *light = light.press();
            if was == ButtonLight::Idle {
                self.peds.button_presses_total += 1;
            }
        }
        let mut reds = 0;
        for (&cr, light) in self.peds.buttons.iter_mut() {
            if light.step(dt) {
                reds += 1;
            }
            if light.red() {
                if let Some(info) = self.peds.crossings.get(cr as usize) {
                    for &(lane, s) in &info.lanes {
                        let v = holds.entry(lane).or_default();
                        if !v.iter().any(|h| h.crossing == cr) {
                            v.push(Hold { s, depth: HOLD_DEPTH, crossing: cr });
                        }
                    }
                }
            }
        }
        self.peds.buttons.retain(|_, l| *l != ButtonLight::Idle);
        self.peds.button_reds_total += reds;
        self.peds.occupants = occ;
        let mut nets = feet.box_nets;
        nets.sort_unstable();
        nets.dedup_by_key(|x| x.0);
        for (_, ring, node) in nets {
            let e = self.peds.box_nets_by_node.entry(node).or_default();
            if ring {
                self.peds.box_ring_total += 1;
                e.0 += 1;
            } else {
                self.peds.box_starve_total += 1;
                e.1 += 1;
            }
        }
        self.peds.waiting_now = feet.waiting;
        self.peds.riders_waiting_now = feet.riders_waiting;
        // [r29-cycling] The leading walk interval is the crosswalks' called
        // on foot.
        let walk_calls: Vec<u64> = feet.calls.iter().map(|c| c.iter().enumerate().take(64).filter(|(_, x)| **x).fold(0u64, |m, (a, _)| m | 1 << a)).collect();
        let bikes = self.bike_queues(&feet.bike_calls);
        self.traffic.set_pedestrians(holds, feet.calls);
        self.traffic.set_walk_calls(walk_calls);
        self.traffic.set_bike_queue(bikes);
        self.traffic.set_unmarked(watch);
        self.traffic.set_in_lane(in_lane);
    }

    /// [fourth fix pass] The signals' bike demand: per intersection and
    /// approach, the riders its stop line's detector loop sees (`calls`) and
    /// every rider standing in a queue behind one of them (the `held_by`
    /// chain to its head). A count, not a flag: the green a queue gets is
    /// sized to it (`traffic::bike_green`).
    fn bike_queues(&self, calls: &FastMap<CitizenId, (usize, usize)>) -> Vec<Vec<u16>> {
        let mut out: Vec<Vec<u16>> = self.traffic.net.intersections.iter().map(|i| vec![0; if i.signalized { i.approaches } else { 0 }]).collect();
        let mut add = |(k, ap): (usize, usize)| {
            if let Some(x) = out.get_mut(k).and_then(|v| v.get_mut(ap)) {
                *x = x.saturating_add(1);
            }
        };
        for &at in calls.values() {
            add(at);
        }
        for &id in self.peds.held_by.keys() {
            if calls.contains_key(&id) {
                continue;
            }
            let mut head = id;
            for _ in 0..256 {
                match self.peds.held_by.get(&head) {
                    Some(&o) if o != id => head = o,
                    _ => break,
                }
            }
            if let Some(&at) = calls.get(&head) {
                add(at);
            }
        }
        out
    }

    /// Match the walk graph's crossings to the lane network: which are
    /// signalised (and across which approach), and where each lane meets
    /// them. Also the stop lines before signalised crosswalks.
    /// [tools] `refresh_crossings` now, after junction signals or the
    /// crossings changed without a rebuild of either network.
    pub(super) fn refresh_crossings_now(&mut self) {
        self.peds.key = (u64::MAX, u64::MAX);
        self.refresh_crossings();
    }

    fn refresh_crossings(&mut self) {
        let key = (self.walk.version, self.traffic.net.version);
        if self.peds.key == key && self.peds.crossings.len() == self.walk.crossings.len() {
            return;
        }
        self.peds.key = key;
        let net = &self.traffic.net;
        let roads = &self.roads;
        let mut stop_lines = FastMap::default();
        let infos: Vec<CrossingInfo> = self
            .walk
            .crossings
            .iter()
            .map(|c| {
                // [footbridge] A crosswalk its footbridge replaced has no
                // walk light (nobody calls the phase) and no stop line.
                // [walk-crossings] A slip road's mouth has walk lights when
                // its junction has signals (and no button of its own), and
                // only an off-ramp's: its traffic waits at the red while the
                // walkers cross. Traffic turns into an on-ramp from every
                // approach, on every green, so its mouth has no safe walk
                // light (G11: walkers there held up the whole junction).
                let off_ramp_only = |n: NodeId| {
                    roads.try_segment(c.segment).is_some_and(|sg| {
                        let (arriving, leaving) = if sg.b == n { (sg.lanes_fwd, sg.lanes_bwd) } else { (sg.lanes_bwd, sg.lanes_fwd) };
                        arriving > 0 && leaving == 0
                    })
                };
                let lit = c.kind == CrossingKind::Junction || (c.ramp && !c.button && c.node.is_some_and(off_ramp_only));
                let signal = c.node.filter(|_| lit && !c.closed).and_then(|n| {
                    let k = *net.node_intersection.get(n.0 as usize)?;
                    let inter = net.intersections.get(k)?;
                    if !inter.signalized || roads.nodes.len() <= n.0 as usize {
                        return None;
                    }
                    let ap = roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_street()).position(|s| s == c.segment)?;
                    (ap < inter.approaches).then_some((k as u32, ap as u32))
                });
                let lanes: Vec<(LaneId, f32)> = net
                    .lanes_on(&c.segment)
                    .map(|ls| ls.iter().map(|&l| (l, (net.lanes[l as usize].project(c.mid).0 - CROSSWALK_HALF - 0.3).max(0.0))).collect())
                    .unwrap_or_default();
                if let (Some(_), Some(n)) = (signal, c.node) {
                    // [r29-cycling] An advanced stop line: on a street the
                    // cars stop `BIKE_BOX_DEPTH_M` short of the crosswalk,
                    // behind the bike box the riders wait in (they were
                    // drawn standing on the front cars).
                    let back = super::riders::bike_box(roads, c).map_or(0.0, |b| b.1);
                    for &(l, s) in &lanes {
                        if net.lanes[l as usize].end_node == n {
                            stop_lines.insert(l, (s - back).max(0.0));
                        }
                    }
                }
                CrossingInfo { signal, lanes }
            })
            .collect();
        // [walk-crossings] A slip road's mouth is open to walkers only as a
        // proper crossing: with the junction's walk lights (then marked, so
        // drivers turning in give way), a push button or a footbridge.
        for (c, info) in self.walk.crossings.iter_mut().zip(&infos) {
            if c.ramp && !c.closed && !c.button {
                c.shut = info.signal.is_none();
                c.kind = if c.shut { CrossingKind::Informal } else { CrossingKind::Junction };
            }
        }
        self.peds.crossings = infos;
        let nodes = &self.walk.nodes;
        self.peds.cross_grid = crate::geom::Grid::new(
            16.0,
            self.walk.crossings.iter().map(|c| {
                let (a, b) = (nodes[c.a as usize].pos, nodes[c.b as usize].pos);
                (a.min(b), a.max(b))
            }),
        );
        *self.traffic.peds.stop_lines.for_net(&self.traffic.net) = stop_lines;
        self.refresh_cores();
    }

    /// [tools] The light of push-button crossing `cr` for traffic.
    pub fn button_light(&self, cr: u32) -> ButtonLight {
        self.peds.buttons.get(&cr).copied().unwrap_or_default()
    }

    /// [services] A siren vehicle is coming up to crossing `cr`: walkers
    /// keep off it and those on it hurry clear.
    fn siren_at_crossing(&self, cr: u32) -> bool {
        self.peds.crossings.get(cr as usize).is_some_and(|info| info.lanes.iter().any(|&(l, s)| self.traffic.siren_near(l, s)))
    }

    /// Seconds before the first vehicle moving at `min_v` or more reaches
    /// crossing `cr`.
    pub(super) fn crossing_gap(&self, cr: u32, min_v: f32) -> f32 {
        let Some(info) = self.peds.crossings.get(cr as usize) else { return f32::INFINITY };
        info.lanes.iter().map(|&(l, s)| self.traffic.time_to_crossing_above(l, s, HOLD_DEPTH, min_v)).fold(f32::INFINITY, f32::min)
    }

    /// [w1-roads] Has a driver stood at crossing `cr` (just before it, on
    /// one of its lanes) for `ZEBRA_PATIENCE` or more?
    pub(super) fn driver_kept_waiting(&self, cr: u32) -> bool {
        self.driver_waiting(cr, rule::ZEBRA_PATIENCE_S)
    }

    /// [w1-roads] Has a driver stood at crossing `cr` (just before it, on
    /// one of its lanes) for `secs` or more?
    pub(super) fn driver_waiting(&self, cr: u32, secs: f32) -> bool {
        self.driver_waiting_where(cr, secs, |_| true)
    }

    /// [r19-jams] Is a driver standing at crossing `cr` held up by that
    /// crossing itself (people on it), not by a jam beyond it? Then the
    /// walkers coming up are what keeps it there, and walking through
    /// "between the standing cars" (`JAM_WALK_THROUGH`) only keeps it there
    /// for good: on Harvey's day-81 save a steady evening stream of walkers
    /// at the zebra by (662,676), each holding back four ticks and then
    /// stepping out, kept the cars there standing for three hours and more
    /// (40 vehicles queued back over the junction behind).
    pub(super) fn driver_held_by_crossing(&self, cr: u32) -> bool {
        self.driver_held_by_crossing_for(cr, rule::GREEN_WAIT_S)
    }

    /// `driver_held_by_crossing`, standing `secs` or more.
    pub(super) fn driver_held_by_crossing_for(&self, cr: u32, secs: f32) -> bool {
        use crate::traffic::StopReason;
        self.driver_waiting_where(cr, secs, |id| {
            matches!(self.traffic.stop_reason(id), StopReason::Pedestrians { crossing: Some(x) } | StopReason::Jaywalker { crossing: Some(x) } if x == cr)
        })
    }

    /// `driver_waiting`, counting only drivers for which `keep` holds.
    fn driver_waiting_where(&self, cr: u32, secs: f32, keep: impl Fn(crate::traffic::CarId) -> bool) -> bool {
        let Some(info) = self.peds.crossings.get(cr as usize) else { return false };
        let t = &self.traffic;
        let reach = rule::ZEBRA_WAIT_REACH_M;
        let standing = |id: crate::traffic::CarId| t.cars.get(id).is_some_and(|c| c.v < 0.5 && c.stalled >= secs) && keep(id);
        info.lanes.iter().any(|&(l, s)| {
            t.net.lanes.get(l as usize).is_some_and(|lane| {
                lane.cars.iter().any(|&id| t.cars.get(id).is_some_and(|c| c.s <= s + 0.5 && s - c.s < reach) && standing(id))
                    // [r2-traffic] Or at the end of a lane leading onto it
                    // (a crossing over a junction's or a dead end's turn).
                    || (s < reach && lane.prev.iter().filter_map(|&p| t.net.lanes.get(p as usize)).any(|pl| pl.cars.last().is_some_and(|&id| t.cars.get(id).is_some_and(|c| pl.length - c.s + s < reach) && standing(id))))
            })
        })
    }

    /// [emergency] The room a walker has either side of the line from `a`
    /// to `b` (m, - left, + right): on a pavement, from the building line
    /// to the kerb; on a crossing, the zebra's depth; anywhere else (lot
    /// paths, parks, plazas) a good width.
    pub(super) fn walk_room(&self, a: Vec2, b: Vec2) -> (f32, f32) {
        let open = (-OPEN_ROOM, OPEN_ROOM);
        // [footbridge] Up a footbridge's stairs or on its deck: within its
        // width, not out over the street beside it. ([r45-crowd] However
        // short the leg: a spiral's are half a meter, and people passed each
        // other in the air beside it.)
        if let Some(half) = self.walk.floors.room_on_leg(a, b) {
            return (-half, half);
        }
        if let Some(room) = self.walk.steps.room_on_leg(a, b) {
            return room;
        }
        let len = a.distance(b);
        if len < 0.5 {
            return open;
        }
        if self.walk.crossing_between(a, b).is_some() {
            return (-CROSSWALK_HALF - 0.4, CROSSWALK_HALF + 0.4);
        }
        let dir = (b - a) / len;
        let right = Vec2::new(-dir.y, dir.x);
        let mid = (a + b) * 0.5;
        // [footbridge] Along a raised path (on a viaduct, a bridge): on its
        // deck, not in the air (or on the water) beside it.
        for sid in self.roads.segments_near(mid, crate::roads::PATH_HALF_WIDTH) {
            let s = self.roads.segment(sid);
            if s.kind != crate::roads::RoadKind::Path || !(s.bridge || s.viaduct) {
                continue;
            }
            let (pa, pb) = self.roads.segment_points(sid);
            let q = crate::geom::project_on_segment(mid, pa, pb).1;
            if q.distance(mid) < crate::roads::PATH_HALF_WIDTH && (pb - pa).normalize_or_zero().dot(dir).abs() > 0.7 {
                let half = crate::roads::PATH_HALF_WIDTH - 0.4;
                return (-half, half);
            }
        }
        // (Further off than this it is no street's sidewalk.)
        let Some((sid, t, q)) = self.roads.nearest_where_within(mid, STREET_REACH, crate::roads::Segment::is_street) else { return open };
        debug_assert_eq!(self.roads.nearest_street(mid).map(|x| x.0), Some(sid));
        let hw = self.roads.segment(sid).half_width();
        let to = q - mid;
        let d = to.length();
        // A pavement: alongside the street, within its width of the kerb.
        if d < hw + crate::zoning::SIDEWALK + 0.6 && d > hw && (to / d.max(1e-3)).dot(dir).abs() < 0.5 {
            let kerb = (d - hw - KERB_MARGIN).max(0.2);
            let wall = (hw + crate::zoning::SIDEWALK - d - KERB_MARGIN).max(0.2);
            return if to.dot(right) > 0.0 { (-wall, kerb) } else { (-kerb, wall) };
        }
        // [r46-fix] On a lot beside a street that runs higher or lower than it a
        // wall stands between the two (`landscape::held_band`): they keep off
        // it, on their own side. (They walked along inside it.)
        if self.relief && (to / d.max(1e-3)).dot(dir).abs() < 0.5 && (self.road_height(sid, t) - self.ground_height(mid)).abs() > 0.5 {
            let (pa, pb) = self.roads.segment_points(sid);
            let near = [a, b].into_iter().map(|p| crate::geom::project_on_segment(p, pa, pb).1.distance(p)).fold(d, f32::min);
            let (face, back) = crate::landscape::held_band(self.roads.segment(sid), crate::landscape::Hold::Bench);
            if near > face {
                let clear = (near - back - crate::walk::HALF_BODY).min(OPEN_ROOM);
                return if to.dot(right) > 0.0 { (-OPEN_ROOM, clear) } else { (-clear, OPEN_ROOM) };
            }
        }
        open
    }

    /// [r27-walkjam] What a walker at crossing `cr` sees, for probes and
    /// the inspector: the gap in moving traffic (s), a driver standing at it
    /// `GREEN_WAIT` or more, and one the crossing itself holds.
    pub fn crossing_wait_why(&self, cr: u32) -> (f32, bool, bool) {
        (self.crossing_gap(cr, 0.5), self.driver_waiting(cr, rule::GREEN_WAIT_S), self.driver_held_by_crossing(cr))
    }

    /// On the way to a shift that has already started.
    pub(super) fn late_for_work(&self, id: CitizenId, purpose: Purpose) -> bool {
        if purpose != Purpose::Work {
            return false;
        }
        let c = &self.citizens[id];
        let hour = self.clock.hour() as u8;
        self.on_shift(c, hour)
    }

    /// How likely this citizen is to jaywalk right now.
    fn jaywalk_chance_of(&self, id: CitizenId, late: bool) -> f32 {
        let c = &self.citizens[id];
        let (caution, hedonism) = self.peds.walkers.get(&id).map(|w| (w.caution, w.hedonism)).unwrap_or_else(|| driver_traits(c.seed));
        jaywalk_chance(c.age, caution, hedonism, c.drunk, late)
    }

    /// A walking route for this citizen: a jaywalker may plan to cut
    /// straight over the street mid-block.
    pub(super) fn walk_route_for(&self, id: CitizenId, from: Vec2, to: Vec2, purpose: Purpose) -> Option<(Vec<Vec2>, Vec<u32>)> {
        crate::prof_scope!("walk_route_for");
        let p = self.jaywalk_chance_of(id, self.late_for_work(id, purpose));
        let jaywalk = p > 0.0 && hash01(self.citizens[id].seed, self.clock.tick, 0x7a17) < p;
        self.walk.route_with(from, to, Manner { jaywalk, hand: Some(self.hand_of(id)) })
    }

    /// [r45-crowd] The side of the street a citizen likes to walk on: the whole
    /// household the same one.
    pub(super) fn hand_of(&self, id: CitizenId) -> Hand {
        let c = &self.citizens[id];
        hand_by(c.household.map_or(c.seed, super::key64))
    }

    /// [walk-crossings] Plan the rest of a walk again, lawfully, from the
    /// kerb it stands at (`path[idx - 1]`) to where it was going: the
    /// crossing ahead was closed under it (a footbridge or the player took
    /// it away) or a jaywalker tired of waiting for a gap. True when a new
    /// way was found; `path` then starts at that kerb (`idx` 0).
    fn replan_walk(&self, id: CitizenId, path: &mut Vec<Vec2>, idx: &mut usize) -> bool {
        if *idx == 0 {
            return false;
        }
        let from = path[*idx - 1];
        let Some(&dest) = path.last() else { return false };
        let Some((mut pts, _)) = self.walk.route_with(from, dest, Manner { jaywalk: false, hand: Some(self.hand_of(id)) }) else { return false };
        if pts.last().is_none_or(|p| p.distance(dest) > 1e-3) {
            pts.push(dest);
        }
        *path = pts;
        *idx = 0;
        true
    }

    /// [r27-walkjam] `replan_walk`, round crossing `cr`: the walker has
    /// stood at it `WALK_STUCK` ticks (or the corner is full). Taken only
    /// when the way around is not far longer than the rest of the walk
    /// (at most `factor` times it, and `extra` meters).
    fn replan_walk_avoiding(&self, id: CitizenId, path: &mut Vec<Vec2>, idx: &mut usize, cr: u32, factor: f32, extra: f32) -> bool {
        if *idx == 0 || *idx >= path.len() {
            return false;
        }
        let from = path[*idx - 1];
        let Some(&dest) = path.last() else { return false };
        let Some((mut pts, _)) = self.walk.route_avoiding(from, dest, cr, Some(self.hand_of(id))) else { return false };
        if pts.last().is_none_or(|p| p.distance(dest) > 1e-3) {
            pts.push(dest);
        }
        let len = |v: &[Vec2]| v.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        let rest = from.distance(path[*idx]) + len(&path[*idx..]);
        if len(&pts) > rest * factor + extra || pts.windows(2).any(|w| self.walk.crossing_between(w[0], w[1]) == Some(cr)) {
            return false;
        }
        *path = pts;
        *idx = 0;
        true
    }

    /// [r27-crossings] What controls crossing `cr` for someone at its kerb.
    pub(super) fn crossing_control(&self, cr: u32) -> Control {
        let c = &self.walk.crossings[cr as usize];
        if c.kind == CrossingKind::Jay {
            return Control::Jay { lanes: c.lanes };
        }
        if let Some((k, ap)) = self.peds.crossings.get(cr as usize).and_then(|i| i.signal) {
            return Control::Signal { walk: self.traffic.peds.walk_shown(k as usize, ap as usize) };
        }
        if c.button && c.marked() {
            return Control::Button { walk: self.button_light(cr).walk() };
        }
        if c.marked() {
            return Control::Zebra;
        }
        let across_m = self.walk.nodes.get(c.a as usize).zip(self.walk.nodes.get(c.b as usize)).map_or(8.0, |(a, b)| a.pos.distance(b.pos));
        Control::Unmarked { across_m }
    }

    /// [r27-crossings] May this person (a walker, or a rider crossing a
    /// street as a walker would) step onto crossing `cr` now, having stood
    /// at its kerb since tick `since`? The one rule
    /// (`crossing_rule::crossing_decision`).
    pub(super) fn foot_crossing(&self, cr: u32, who: &Crosser, since: u64) -> rule::Decision {
        let waited = self.clock.tick.saturating_sub(since);
        rule::crossing_decision(self.crossing_control(cr), who, waited, self.siren_at_crossing(cr), &AtCrossing { w: self, cr })
    }

    /// [r45-crowd] Would whoever walks with `id` and stands at crossing `cr` as
    /// well step onto it now, too?
    fn friend_may_cross(&self, id: CitizenId, cr: u32) -> bool {
        let Some((f, w)) = self.social.walking_with.get(&id).and_then(|(f, _)| Some((*f, self.peds.walkers.get(f)?))) else { return true };
        match w.waiting {
            Some((c, _, since)) if c == cr => self.may_cross(f, w, cr, since, false).is_some(),
            _ => true,
        }
    }

    /// May this walker step onto crossing `cr` now? `Some(against)` to go
    /// (`against`: jaywalking), `None` to wait.
    pub(super) fn may_cross(&self, id: CitizenId, w: &Walker, cr: u32, since: u64, late: bool) -> Option<bool> {
        // Drink makes a gap look bigger than it is.
        let gap_seen = self.citizens.get(id).map_or(1.0, |c| 1.0 + (c.drunk - DRUNK * 0.5).max(0.0) * 3.0 * hash01(c.seed, since, cr as u64));
        let speed_mps = self.config.walk_speed / self.config.traffic_seconds_per_tick.max(0.1);
        let who = Crosser { caution: w.caution, late, gap_seen, speed_mps };
        self.foot_crossing(cr, &who, since).go()
    }

    /// One tick of walking for `id` (on foot, `Activity::Traveling`): true
    /// once the path is done.
    pub(super) fn step_walker(&mut self, id: CitizenId, feet: &mut Feet) -> bool {
        crate::prof_scope!("step_walker");
        let tick = self.clock.tick;
        let speed = self.config.walk_speed;
        let (seed, mut start) = {
            let c = &mut self.citizens[id];
            c.prev_pos = c.pos;
            c.prev_heading = c.heading;
            (c.seed, c.pos)
        };
        let me = crate::standing::who(id);
        let late = match &self.citizens[id].activity {
            Activity::Traveling { purpose, .. } => self.late_for_work(id, *purpose),
            _ => false,
        };
        let mut act = std::mem::replace(&mut self.citizens[id].activity, Activity::Idle);
        let Activity::Traveling { path, idx, .. } = &mut act else {
            self.citizens[id].activity = act;
            return false;
        };
        let key = path_key(path);
        let mut w = match self.peds.walkers.get(&id) {
            Some(w) => *w,
            None => {
                let (caution, hedonism) = driver_traits(seed);
                let keep = keep_of(seed);
                // [sc-people] Slower for small children and the old.
                let pace = (PACE.0 + (PACE.1 - PACE.0) * hash01(seed, 0x9ace, 2)) * crate::pedestrians::age_pace(self.citizens[id].age);
                Walker { key: (usize::MAX, 0, 0), base: start, side: 0.0, keep, abreast: (0.0, 0.0), crossing: None, waiting: None, against: false, caution, hedonism, pace, room: (-SIDESTEP_MAX, SIDESTEP_MAX), room_leg: usize::MAX, level: false, over: 0.0, tried: 0 }
            }
        };
        if w.key != key {
            // A new journey: start from where they stand. [r45-crowd] Of
            // those who come out of one door together, each from a step of
            // their own.
            let n = feet.set_off.entry([start.x.to_bits(), start.y.to_bits()]).or_insert(0);
            *n += 1;
            if *n > 1 {
                start = self.doorstep(start, *n - 1);
                self.citizens[id].prev_pos = start;
            }
            w.key = key;
            let (lead, abreast) = self.place_abreast(id);
            w.keep = keep_of(self.citizens.get(lead).map_or(seed, |c| c.seed));
            w.abreast = abreast;
            (w.base, w.side) = self.set_off_from(start, path, idx);
            w.crossing = None;
            w.waiting = None;
            w.against = false;
            w.room_leg = usize::MAX;
            w.tried = 0;
        }
        let base0 = w.base;
        // [r45-crowd] The points passed from here on (none counted when the
        // way is planned anew within the tick).
        let mut first = *idx;
        // [emergency] Everyone at their own pace.
        let mut heading = self.citizens[id].heading;
        let mut dir = Vec2::from_angle(heading);
        // [social] Walking with a friend: the slower one sets the pace.
        let speed = speed * self.social_pace(id, w.pace, start, dir);
        let mut budget = speed;
        let mut hurried = false;
        let mut wait_at: Option<(u32, Vec2, Vec2, Vec2)> = None;
        let mut rail_wait: Option<usize> = None;
        let mut leg_start = if *idx > 0 { path[*idx - 1] } else { w.base };
        let mut guard = 0;
        while budget > 1e-4 && *idx < path.len() && guard < 256 {
            guard += 1;
            if *idx > 0 {
                if let Some(cr) = self.walk.crossing_between(path[*idx - 1], path[*idx]) {
                    if w.crossing != Some((cr, *idx)) {
                        if w.base.distance(path[*idx - 1]) > 0.5 {
                            // Already on the way over (after a reload).
                            w.crossing = Some((cr, *idx));
                        } else {
                            let since = match w.waiting {
                                Some((c, i, t)) if c == cr && i == *idx => t,
                                _ => tick,
                            };
                            // [walk-crossings] The crossing ahead is gone (a
                            // footbridge replaced it, the player removed it,
                            // a slip road's mouth lost its walk lights), or a
                            // jaywalker has stood long enough waiting for a
                            // gap: plan the rest of the way again, over the
                            // bridge or round by a crossing (Harvey's flag:
                            // people with routes from before the footbridge
                            // bunched at the kerb and ran across together).
                            let c = &self.walk.crossings[cr as usize];
                            let gone = c.closed || c.shut;
                            let tired = c.kind == CrossingKind::Jay && tick.saturating_sub(since) >= JAY_GIVE_UP;
                            // [r27-walkjam] Or stood at one that will not
                            // open (`WALK_STUCK`): once, round it, when the
                            // way round is not far out of the way.
                            let lit = self.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some()) || c.button;
                            let stuck_after = if lit { rule::WALK_STUCK_SIGNAL_TICKS } else { rule::WALK_STUCK_TICKS };
                            let stuck = !gone && !tired && c.kind != CrossingKind::Jay && tick.saturating_sub(since) >= stuck_after && w.tried != cr + 1;
                            if stuck {
                                w.tried = cr + 1;
                            }
                            let round = stuck && self.replan_walk_avoiding(id, path, idx, cr, crate::pedestrians::DETOUR_FACTOR, crate::pedestrians::DETOUR_EXTRA);
                            if stuck && !round {
                                self.peds.stuck_steps_total += 1;
                            }
                            if round || ((gone || tired) && self.replan_walk(id, path, idx)) {
                                if round {
                                    self.peds.stuck_replans_total += 1;
                                } else if gone {
                                    self.peds.replans_total += 1;
                                    self.peds.uses.entry(cr).or_default().replans += 1;
                                } else {
                                    self.peds.jay_give_ups_total += 1;
                                }
                                w.key = path_key(path);
                                w.crossing = None;
                                w.waiting = None;
                                w.against = false;
                                w.room_leg = usize::MAX;
                                leg_start = w.base;
                                first = usize::MAX;
                                continue;
                            }
                            // [r45-crowd] From the place they waited at to
                            // the crossing: that much less of it this tick,
                            // and whoever stands far back moves up first.
                            let (curb, far) = (path[*idx - 1], path[*idx]);
                            let stood = matches!(w.waiting, Some((c, i, _)) if c == cr && i == *idx);
                            let (mouth, side, ahead) = if stood { to_the_mouth(start, curb, far) } else { (0.0, w.side, 0.0) };
                            let near = mouth <= budget * MOVE_UP;
                            // Lights and sirens coming: everyone stays on the curb.
                            // [r45-crowd] (Friends go over together.)
                            let clear = self.may_cross(id, &w, cr, since, late).filter(|_| self.friend_may_cross(id, cr));
                            let cross = clear.filter(|_| near);
                            match cross {
                                Some(against) => {
                                    if stood {
                                        budget = (budget * budget - mouth * mouth).sqrt();
                                        (w.base, w.side) = (curb + (far - curb).normalize_or_zero() * ahead, side);
                                    }
                                    w.crossing = Some((cr, *idx));
                                    w.waiting = None;
                                    w.against = against;
                                    if against {
                                        self.peds.jaywalkers_today += 1;
                                        self.peds.jaywalks_total += 1;
                                    }
                                    let u = self.peds.uses.entry(cr).or_default();
                                    u.at_grade += 1;
                                    u.against += against as u32;
                                }
                                None => {
                                    let mut at = self.curb_place(id, cr, curb, start, stood && near, speed * STEP_TO_PLACE);
                                    // It is clear, and there is no place to
                                    // wait any nearer: up to the crossing, to
                                    // go from there. (They stood 9 m off one
                                    // for good.)
                                    if stood && !near && clear.is_some() && to_the_mouth(at, curb, far).0 > mouth - 1.0 {
                                        let u = (far - curb).normalize_or_zero();
                                        let mouth_at = curb + u.perp() * side + u * ahead;
                                        let up = start + (mouth_at - start).clamp_length_max(budget * MOVE_UP);
                                        if self.peds.room.free(up, w.over, me) {
                                            at = up;
                                        }
                                    }
                                    // [r45-crowd] A full corner: over by
                                    // another crossing, when that is no
                                    // longer than standing this far back.
                                    let back = at.distance(curb);
                                    if !stood && back > FULL_CORNER && w.tried != cr + 1 {
                                        w.tried = cr + 1;
                                        if self.replan_walk_avoiding(id, path, idx, cr, 1.0, back) {
                                            self.peds.full_corner_total += 1;
                                            w.key = path_key(path);
                                            w.crossing = None;
                                            w.waiting = None;
                                            w.room_leg = usize::MAX;
                                            leg_start = w.base;
                                            first = usize::MAX;
                                            continue;
                                        }
                                    }
                                    w.waiting = Some((cr, *idx, since));
                                    wait_at = Some((cr, curb, far, at));
                                    break;
                                }
                            }
                        }
                    }
                    // On the crossing with a siren coming: hurry clear.
                    if self.siren_at_crossing(cr) && !hurried {
                        budget *= SIREN_HURRY;
                        hurried = true;
                    }
                    feet.occupied.push((cr, id));
                    if let Some((k, ap)) = self.peds.crossings.get(cr as usize).and_then(|i| i.signal) {
                        if let Some(x) = feet.calls.get_mut(k as usize).and_then(|v| v.get_mut(ap as usize)) {
                            *x = true;
                        }
                    }
                } else if w.crossing.is_some() {
                    // The street they were out on was taken away under them.
                    w.crossing = None;
                    w.against = false;
                }
            }
            let target = path[*idx];
            let d = w.base.distance(target);
            if d > 1e-4 {
                dir = (target - w.base) / d;
            }
            // [rail-crossing] A level crossing with its lights on: wait at
            // the edge of the track (whoever is on it walks off).
            // ([walk-networks] not down in a tunnel under the track)
            if let Some((k, stop)) = self.rail_stop(w.base, w.base + dir * d.min(budget)).filter(|_| self.walk.level_at_node(target) >= 0.0) {
                w.base = stop;
                budget = 0.0;
                rail_wait = Some(k);
                break;
            }
            if d <= budget {
                // [walk-crossings] Over a footbridge's deck: counted.
                if *idx > 0 {
                    if let Some(k) = self.walk.footbridge_deck(path[*idx - 1], target) {
                        self.peds.uses.entry(k).or_default().bridge += 1;
                    }
                }
                w.base = target;
                leg_start = target;
                *idx += 1;
                budget -= d;
                if w.crossing.is_some_and(|(_, i)| i + 1 == *idx) {
                    w.crossing = None;
                    w.against = false;
                }
            } else {
                w.base += dir * budget;
                budget = 0.0;
            }
        }
        let arrived = *idx >= path.len();
        let passed = idx.saturating_sub(first).min(255) as u8;
        let moved = speed - budget;
        if let Some(k) = rail_wait {
            self.note_rail_wait(k);
        }
        // The leg now being walked, for its width.
        let (leg_idx, leg) = (*idx, (*idx < path.len()).then(|| (leg_start_of(path, *idx, w.base), path[*idx])));
        // [emergency] The width this leg offers.
        if let Some((a, b)) = leg.filter(|_| w.room_leg != leg_idx) {
            (w.room, w.level) = self.walk_leg(a, b, leg_idx == 0);
            w.room_leg = leg_idx;
        }
        w.over = if w.level || leg.is_none() { 0.0 } else { self.level_over_ground(TravelMode::Walk, path, leg_idx, w.base) };
        let level = w.over;
        self.citizens[id].activity = act;

        let pos = if let Some((cr, curb, far, at)) = wait_at {
            // At the curb, in a place of their own, facing the street.
            let u = (far - curb).normalize_or_zero();
            feet.waiting += 1;
            heading = u.y.atan2(u.x);
            // (Not yet in reach of it: they move up first.)
            let there = to_the_mouth(at, curb, far).0 <= speed * MOVE_UP;
            let crossing = &self.walk.crossings[cr as usize];
            let signal = self.peds.crossings.get(cr as usize).and_then(|i| i.signal);
            if let Some((k, ap)) = signal {
                if let Some(x) = feet.calls.get_mut(k as usize).and_then(|v| v.get_mut(ap as usize)) {
                    *x = true;
                }
            } else if crossing.button {
                // [tools] Press the button and wait for the light: drivers
                // do not give way to someone waiting here.
                feet.presses.push(cr);
            } else if there && crossing.marked() && !self.siren_at_crossing(cr) && !(crossing.kind != CrossingKind::Jay && self.driver_kept_waiting(cr)) {
                // About to step onto a zebra: drivers give way (but not to
                // someone standing back for lights and sirens, nor [w1-roads]
                // to someone holding back for a driver kept waiting).
                feet.occupied.push((cr, id));
            }
            at
        } else if rail_wait.is_some() && base0.distance(w.base) < 0.05 && self.peds.room.nobody_stands(start, level, me) {
            // [r45-crowd] At a level crossing's edge already: they keep their
            // place.
            heading = dir.y.atan2(dir.x);
            start
        } else {
            heading = dir.y.atan2(dir.x);
            let right = Vec2::new(-dir.y, dir.x);
            // [emergency] Where in the width of the leg this walker likes to
            // be (further out on a wide path or a plaza).
            let (lo, hi) = w.room;
            let keep = keep_right(w.keep, w.abreast, w.room);
            // [r45-crowd] (Over a crossing they go beside each other as they
            // stood, not all to its right-hand side.)
            if w.crossing.is_none() {
                w.side = (w.side + (keep - w.side) * 0.25).clamp(lo, hi.max(lo));
            }
            // Personal space: past someone going the same way (or standing)
            // with room beside them, else fall in behind; aside for anyone
            // else.
            if !arrived {
                let stride = Stride { me, level, start, base: w.base, dir, side: w.side, room: (lo, hi), back: moved.min(w.base.distance(leg_start)), space: PERSONAL_SPACE };
                let (side, back, inside) = if let Some((cr, _)) = w.crossing { self.over_the_road(&stride, Some(cr), feet) } else { self.peds.room.way_past(&stride, &mut feet.beside) };
                w.side = side;
                w.base -= dir * back;
                self.peds.squeezed_total += inside as u64;
            }
            w.base + right * w.side
        };
        {
            let c = &mut self.citizens[id];
            c.pos = pos;
            c.heading = heading;
            c.passed = passed;
        }
        if arrived {
            self.peds.room.leave(id);
            self.peds.walkers.remove(&id);
        } else {
            self.peds.room.go(id, start, pos, level);
            self.peds.walkers.insert(id, w);
        }
        arrived
    }

    /// `Room::way_past` for someone who walks over a street (by crossing
    /// `cr`): past the others, and [emergency] between the cars of a jam that
    /// stand there, out by the nearer end of each (`CarBodies::step_around`).
    /// [r45-crowd] Each with room of their own there too: twenty at a time
    /// went by a bumper on one line. And around the cars parked on a crosswalk
    /// (on hk_d40 about a hundred are): people went through them.
    pub(super) fn over_the_road(&self, stride: &Stride, cr: Option<u32>, feet: &mut Feet) -> (f32, f32, bool) {
        let room = &self.peds.room;
        let (side, back, inside) = room.way_past(stride, &mut feet.beside);
        let base = stride.base - stride.dir * back;
        let right = stride.dir.perp();
        let street = cr.and_then(|c| self.walk.crossings.get(c as usize)).map(|c| c.segment);
        let around = |p: Vec2| {
            let p = feet.cars.step_around(p, |c| self.car_at_level(c, stride.level));
            street.map_or(p, |s| self.around_the_parked(s, p))
        };
        let p = base + right * side;
        let q = around(p);
        if q == p {
            return (side, back, inside);
        }
        let by = (q - p).dot(right);
        let end = side + by;
        // (No further out, nor back, than up to the next car.)
        let free = |out: f32, back: f32| {
            let there = base + right * (end + out.copysign(by)) - stride.dir * back;
            around(there) == there
        };
        let steps = |most: f32| (1..=8).map(move |k| k as f32 / 8.0 * most);
        let out = steps(AROUND_A_CAR).take_while(|&k| free(k, 0.0)).last().unwrap_or(0.0);
        let most = steps((stride.back - back).clamp(0.0, crate::standing::BACK_MAX)).take_while(|&k| free(0.0, k) && free(out, k)).last().unwrap_or(0.0);
        let span = if by > 0.0 { (end, end + out) } else { (end - out, end) };
        let (side, more, inside) = room.way_past(&Stride { base, side: end, room: span, back: most, ..*stride }, &mut feet.beside);
        (side, back + more, inside)
    }

    /// [r45-crowd] Where on its way a walker at `start` sets off, and how far
    /// to the side of it: on the first leg beside where they stand, when they
    /// stand near its start (a step off a door, back from a curb), not by way
    /// of that point.
    fn set_off_from(&self, start: Vec2, path: &[Vec2], idx: &mut usize) -> (Vec2, f32) {
        let (0, [a, b, ..]) = (*idx, path) else { return (start, 0.0) };
        let len = a.distance(*b);
        if len < 0.5 || start.distance(*a) > SET_OFF_WITHIN || self.walk.crossing_between(*a, *b).is_some() || self.walk.level_at_node(*a) != 0.0 || self.walk.level_at_node(*b) != 0.0 {
            return (start, 0.0);
        }
        let dir = (*b - *a) / len;
        let rel = start - *a;
        *idx = 1;
        (*a + dir * rel.dot(dir).clamp(0.0, len), rel.dot(Vec2::new(-dir.y, dir.x)))
    }

    /// Cars that went over a crossing with someone on it: a near miss, or
    /// (faster, or unluckier) someone hurt, the driver stopped, 911 called
    /// and an ambulance on its way.
    fn handle_ped_conflicts(&mut self) {
        let conflicts = std::mem::take(&mut self.traffic.peds.conflicts);
        let tick = self.clock.tick;
        for (car, cr, speed) in conflicts {
            let ped = self.peds.occupants.iter().filter(|x| x.0 == cr).map(|x| x.1).find(|p| self.citizens.get(*p).is_some_and(walking) && self.peds.walkers.get(p).is_some_and(|w| w.crossing.is_some_and(|x| x.0 == cr)));
            let Some(ped) = ped else { continue };
            let Some(driver) = self.traffic.cars.get(car).map(|c| c.citizen) else { continue };
            let against = self.peds.walkers.get(&ped).is_some_and(|w| w.against);
            // [r27-crossings] Where: a crosswalk (the driver should have
            // stopped), an unmarked crossing or a jaywalk (the person's risk).
            let crossing = self.walk.crossings.get(cr as usize);
            let cause = match crossing {
                _ if against => PedCause::Jaywalk,
                Some(x) if x.kind == CrossingKind::Jay => PedCause::Jaywalk,
                Some(x) if x.marked() => PedCause::Crosswalk,
                _ => PedCause::Unmarked,
            };
            let segment = crossing.map_or(u32::MAX, |x| x.segment.0);
            let (pseed, pdrunk, pos) = {
                let c = &self.citizens[ped];
                (c.seed, c.drunk, c.pos)
            };
            let chance = if speed < HURT_SPEED { 0.0 } else { ((speed - HURT_SPEED) / 10.0).clamp(0.0, 1.0) * 0.3 + if pdrunk >= DRUNK { 0.1 } else { 0.0 } };
            let hurt = hash01(pseed, tick, cr as u64 ^ 0x4817) < chance;
            let place = self.walk_place(pos);
            if hurt {
                self.peds.collisions_today += 1;
                self.peds.collisions_total += 1;
                // [r2-traffic] The driver pulls over to the kerb (out of
                // the traffic, which goes on past) unless it is in the
                // middle of a junction: it used to stop dead in its lane
                // for minutes with everyone stuck behind it (K29).
                let in_junction = self.traffic.cars.get(car).and_then(|c| c.route.get(c.idx)).is_some_and(|&l| self.traffic.net.lanes[l as usize].is_connector());
                if in_junction {
                    if let Some(c) = self.traffic.cars.get_mut(car) {
                        c.v = 0.0;
                        c.hold = c.hold.max(150.0);
                    }
                } else if self.traffic.cars.contains_key(car) {
                    self.traffic.pull_over(car, 150.0);
                }
                {
                    let c = &mut self.citizens[ped];
                    c.activity = Activity::Idle;
                    c.inside = None;
                    c.prev_pos = c.pos;
                    c.mood = (c.mood - 0.2).max(0.0);
                    c.next_decision_tick = tick + crate::services::MEDICAL_GIVE_UP + 120;
                    c.thought = "Hit by a car. Everything hurts.".to_string();
                    c.remember(tick, format!("Hit by a car crossing the street by {place}."));
                }
                self.peds.walkers.remove(&ped);
                let drivers: Vec<CitizenId> = [driver].into_iter().filter(|d| self.citizens.contains_key(*d)).collect();
                if let Some(d) = drivers.first().copied() {
                    let c = &mut self.citizens[d];
                    c.remember(tick, format!("Hit someone crossing the street by {place}."));
                    c.mood = (c.mood - 0.15).max(0.0);
                }
                let at_fault = if cause == PedCause::Crosswalk { drivers.first().copied() } else { None };
                let caller = self.ped_witness(pos, &[ped, driver]);
                if let Some(near) = self.ped_building_near(pos) {
                    self.report_crash(pos, near, &drivers, &[ped], at_fault, caller);
                }
                self.people_hit_news(ped, pos, segment, cause);
            } else {
                self.peds.near_misses_today += 1;
                self.peds.near_misses_total += 1;
                let c = &mut self.citizens[ped];
                c.remember(tick, format!("A car nearly hit me crossing by {place}."));
                c.mood = (c.mood - 0.02).max(0.0);
            }
            self.peds.recent.push(PedIncident { tick, pos, citizen: ped, speed, hurt, jaywalking: against, cause });
            self.note_danger(DangerMark { tick, pos, segment, hurt, cause, driver_fault: cause == PedCause::Crosswalk });
            if self.peds.recent.len() > KEEP_INCIDENTS {
                self.peds.recent.remove(0);
            }
        }
    }

    fn ped_building_near(&self, p: Vec2) -> Option<BuildingId> {
        self.buildings.iter().filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, l.center.distance_squared(p)))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
    }

    fn walk_place(&self, p: Vec2) -> String {
        self.ped_building_near(p).and_then(|b| self.buildings.get(b)).map(|b| b.name.clone()).unwrap_or_else(|| "the street".to_string())
    }

    /// Somebody close enough to see it and call it in.
    fn ped_witness(&self, p: Vec2, except: &[CitizenId]) -> Option<CitizenId> {
        self.citizens
            .iter()
            .filter(|(id, c)| !except.contains(id) && !c.asleep && c.out_alone() && c.inside.is_none() && !matches!(c.activity, Activity::OnTrain { .. } | Activity::OnMetro { .. } | Activity::Arriving))
            .map(|(id, c)| (id, c.pos.distance(p)))
            .filter(|(_, d)| *d < 300.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::IdleMind;
    use crate::pedestrians::CAUTIOUS;

    fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
    }

    fn run(w: &mut World, ticks: usize) {
        let mut minds = IdleMind;
        for _ in 0..ticks {
            w.tick(&mut minds);
        }
    }

    /// A signalised crossroads with homes in two corners, lived in.
    fn town() -> World {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 180.0), LandUse::Residential);
        w.add_zone(square(-190.0, 10.0, 180.0), LandUse::Residential);
        run(&mut w, 8 * 60);
        let sites: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
        for id in sites {
            w.finish_construction(id);
        }
        let mut guard = 0;
        while w.citizens.len() < 24 && guard < 24 {
            run(&mut w, 60);
            guard += 1;
        }
        assert!(w.citizens.len() >= 24, "people moved in: {}", w.citizens.len());
        w
    }

    fn seeds(f: impl Fn(f32, f32) -> bool, n: usize) -> Vec<u64> {
        (1u64..)
            .filter(|&s| {
                let (c, h) = driver_traits(s);
                f(c, h)
            })
            .take(n)
            .collect()
    }

    /// The crossroads' first signalised crosswalk: crossing, intersection,
    /// approach, and its two kerbs.
    fn crosswalk(w: &World) -> (u32, usize, usize, Vec2, Vec2) {
        let (cr, info) = w.peds.crossings.iter().enumerate().find(|(_, i)| i.signal.is_some()).expect("a signalised crosswalk");
        let (k, ap) = info.signal.unwrap();
        let c = &w.walk.crossings[cr];
        (cr as u32, k as usize, ap as usize, w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos)
    }

    /// Set a citizen walking `path` from its start, with this seed's traits.
    fn walker(w: &mut World, id: CitizenId, seed: u64, path: Vec<Vec2>) {
        w.peds.walkers.remove(&id);
        let c = &mut w.citizens[id];
        c.seed = seed;
        c.age = 30;
        c.drunk = 0.0;
        c.inside = None;
        c.mode = TravelMode::Walk;
        c.pos = path[0];
        c.prev_pos = path[0];
        c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
        c.next_decision_tick = u64::MAX;
    }

    /// Everyone stays indoors and decides nothing.
    fn quiet(w: &mut World) {
        for c in w.citizens.values_mut() {
            if let Some(h) = c.home {
                c.activity = Activity::AtHome;
                c.inside = Some(h);
            }
            c.next_decision_tick = u64::MAX;
        }
    }

    fn until_dont_walk(w: &mut World, k: usize, ap: usize) {
        let mut guard = 0;
        while w.traffic.peds.walk_shown(k, ap) && guard < 200 {
            run(w, 1);
            guard += 1;
        }
        assert!(!w.traffic.peds.walk_shown(k, ap));
    }

    #[test]
    fn a_walker_waits_at_the_kerb_for_the_walk_light() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, k, ap, a, b) = crosswalk(&w);
        let sid = w.walk.crossings[cr as usize].segment;
        let hw = w.roads.segment(sid).half_width();
        let (s0, s1) = w.roads.segment_points(sid);
        until_dont_walk(&mut w, k, ap);
        let id = w.citizens.keys().next().unwrap();
        walker(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], vec![a, b]);
        let (mut waited, mut crossed) = (0, false);
        for _ in 0..200 {
            run(&mut w, 1);
            let Some(st) = w.peds.walkers.get(&id).copied() else { break };
            let pos = w.citizens[id].pos;
            if st.waiting.is_some() {
                waited += 1;
                let off = crate::geom::project_on_segment(pos, s0, s1).1.distance(pos);
                assert!(off > hw + 0.3, "waits on the pavement, not in the road: {off} from the centre line, half width {hw}");
            }
            if st.crossing.is_some() && !crossed {
                crossed = true;
                assert!(w.traffic.peds.walk_shown(k, ap), "stepped out on the walk light");
                assert!(!st.against);
            }
        }
        assert!(waited >= 1, "had to wait");
        assert!(crossed, "got across");
        assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "arrived");
        assert_eq!(w.peds.jaywalkers_today, 0);
    }

    /// Walkers with these seeds put at the kerb on don't walk, one after
    /// another, on an empty road: how many went against the light.
    fn red_light_trials(seeds: &[u64]) -> u32 {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (_, k, ap, a, b) = crosswalk(&w);
        let id = w.citizens.keys().next().unwrap();
        let mut against = 0;
        for &seed in seeds {
            until_dont_walk(&mut w, k, ap);
            walker(&mut w, id, seed, vec![a, b]);
            run(&mut w, 1);
            if w.peds.walkers.get(&id).is_some_and(|s| s.crossing.is_some() && s.against) {
                against += 1;
                assert!(!w.traffic.peds.walk_shown(k, ap));
            }
            w.citizens[id].activity = Activity::Idle;
            w.peds.walkers.remove(&id);
            run(&mut w, 1);
        }
        against
    }

    /// [r27-crossings] Harvey: "pedestrians need the crossing signal at
    /// intersections to cross a street". Nobody goes against the walk
    /// light, not the rebels on an empty road either.
    #[test]
    fn nobody_crosses_against_the_walk_light_not_even_rebels() {
        assert_eq!(red_light_trials(&seeds(|c, _| c > CAUTIOUS, 10)), 0, "the cautious wait for the light");
        assert_eq!(red_light_trials(&seeds(|c, h| c < 0.15 && h > 0.8, 30)), 0, "and so do the rebels");
    }

    /// [r27-crossings] The drivers' side of the crossing rule (Harvey
    /// 2026-12-04): on a crosswalk every lane is held while someone is on
    /// it and let go once they are off it (flag 20: a rider ridden off down
    /// the street kept a car standing 18 s); off one (a jaywalk) a driver
    /// brakes only on the lane the person is in or walks into within the
    /// tick, not the lanes further on nor those behind them.
    #[test]
    fn drivers_hold_a_crosswalk_while_someone_is_on_it_and_brake_for_a_jaywalker_only_in_their_lane() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, _, _, _, b) = crosswalk(&w);
        let lanes = w.peds.crossings[cr as usize].lanes.clone();
        assert!(lanes.len() >= 2, "a crossing over both ways: {lanes:?}");
        let id = w.citizens.keys().next().unwrap();
        {
            let c = &mut w.citizens[id];
            c.inside = None;
            c.mode = TravelMode::Walk;
        }
        // One tick's holds (or emergency watch) with the person at `at`,
        // having moved `moved` (and facing that way).
        let held = |w: &mut World, at: Vec2, moved: Vec2| -> (Vec<LaneId>, Vec<LaneId>) {
            let mut feet = w.feet_begin();
            w.citizens[id].pos = at;
            w.citizens[id].prev_pos = at - moved;
            w.citizens[id].heading = moved.y.atan2(moved.x);
            feet.occupied.push((cr, id));
            w.feet_end(feet);
            let of = |m: &BTreeMap<LaneId, Vec<Hold>>| lanes.iter().filter(|(l, _)| m.get(l).is_some_and(|v| v.iter().any(|h| h.crossing == cr))).map(|x| x.0).collect::<Vec<_>>();
            (of(&w.traffic.peds.holds), of(&w.traffic.peds.watch))
        };
        let mid_of = |w: &World, (l, s): (LaneId, f32)| w.traffic.net.lanes[l as usize].point_at(s + HOLD_DEPTH * 0.5).0;
        let (m0, m1) = (mid_of(&w, lanes[0]), mid_of(&w, lanes[1]));
        let away = (m0 - m1).normalize();
        // On the crosswalk: every lane, whichever way they go.
        assert_eq!(held(&mut w, m0, away * 2.0).0.len(), lanes.len(), "a crosswalk in use: every lane");
        // Over and on the far pavement, walking off: none.
        let far = b + (b - m0).normalize() * 1.0;
        assert!(held(&mut w, far, (b - m0).normalize() * 3.0).0.is_empty(), "off it: let go");
        // A rider ridden off down the street, in the first lane's line 15 m
        // on: not on the crossing.
        let along = w.traffic.net.lanes[lanes[0].0 as usize].point_at(lanes[0].1).1;
        assert!(held(&mut w, m0 + along * 15.0, along * 16.0).0.is_empty(), "gone down the street: let go");
        // The same spot as a jaywalk: nobody stops for it; a driver only
        // brakes in the lane the person is in, or the one they walk into.
        w.walk.crossings[cr as usize].kind = CrossingKind::Jay;
        let (holds, watch) = held(&mut w, m0, away * 2.0);
        assert!(holds.is_empty(), "nobody stops for a jaywalker");
        assert_eq!(watch, vec![lanes[0].0], "walking away from the second lane: only the lane they are in");
        assert_eq!(held(&mut w, m0, -away * 2.0).1.len(), 2, "walking into the second: that one too");
    }

    /// [r27-walkjam] Walkers coming up behind someone standing still on a
    /// pavement with room beside them go round, not into a line behind.
    #[test]
    fn walkers_pass_someone_standing_on_the_pavement() {
        let mut w = town();
        quiet(&mut w);
        let route = w.walk.route(Vec2::new(-250.0, -8.0), Vec2::new(-30.0, -8.0)).expect("a pavement route").0;
        // The point of the route 100 m along: where the one standing stands.
        let mut along = 0.0;
        let mut stand = route[0];
        let mut dir = Vec2::X;
        for p in route.windows(2) {
            let l = p[0].distance(p[1]);
            if along + l >= 100.0 {
                dir = (p[1] - p[0]).normalize();
                stand = p[0] + dir * (100.0 - along);
                break;
            }
            along += l;
        }
        let ids: Vec<CitizenId> = w.citizens.keys().take(11).collect();
        let (still_one, others) = (ids[0], &ids[1..]);
        let still_path = vec![stand, stand + dir * 50.0];
        let seed = w.citizens[still_one].seed;
        walker(&mut w, still_one, seed, still_path.clone());
        let tick = w.clock.tick;
        w.peds.walkers.insert(still_one, Walker { key: path_key(&still_path), base: stand, pace: 0.0, waiting: Some((0, 1, tick)), ..Default::default() });
        for &id in others {
            let seed = w.citizens[id].seed;
            walker(&mut w, id, seed, route.clone());
        }
        let mut stood: HashMap<CitizenId, u32> = HashMap::new();
        let mut worst = 0;
        for _ in 0..150 {
            run(&mut w, 1);
            let at = w.citizens[still_one].pos;
            for &id in others {
                let c = &w.citizens[id];
                if !matches!(c.activity, Activity::Traveling { .. }) {
                    continue;
                }
                let behind = (at - c.pos).dot(dir);
                let e = stood.entry(id).or_insert(0);
                *e = if c.pos.distance(c.prev_pos) < 0.3 && behind > -0.5 && behind < 6.0 { *e + 1 } else { 0 };
                worst = worst.max(*e);
            }
            if others.iter().all(|&id| !matches!(w.citizens[id].activity, Activity::Traveling { .. })) {
                break;
            }
        }
        assert!(worst <= 2, "someone stood behind the one standing still for {worst} ticks");
        assert!(others.iter().all(|&id| !matches!(w.citizens[id].activity, Activity::Traveling { .. })), "everyone got past and there");
    }

    /// [r27-walkjam] A walker who has stood at a crossing far longer than
    /// its light ever takes (one that will not open) plans round it, by the
    /// junction's other crosswalks, and gets there.
    #[test]
    fn a_walker_at_a_crossing_that_never_opens_plans_round_it() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, k, ap, a, b) = crosswalk(&w);
        let u = (b - a).normalize();
        let (path, _) = w.walk.route(a - u * 6.0, b + u * 6.0).expect("a way over");
        assert!(path.windows(2).any(|p| w.walk.crossing_between(p[0], p[1]) == Some(cr)), "planned over the crosswalk");
        until_dont_walk(&mut w, k, ap);
        let id = w.citizens.keys().next().unwrap();
        walker(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
        let mut guard = 0;
        while !w.peds.walkers.get(&id).is_some_and(|s| s.waiting.is_some_and(|x| x.0 == cr)) && guard < 30 {
            run(&mut w, 1);
            guard += 1;
        }
        let st = w.peds.walkers[&id];
        let (_, i, _) = st.waiting.expect("waiting at the kerb for the walk light");
        // As if it had stood there all along.
        w.peds.walkers.insert(id, Walker { waiting: Some((cr, i, w.clock.tick - rule::WALK_STUCK_SIGNAL_TICKS)), ..st });
        run(&mut w, 1);
        assert_eq!(w.peds.stuck_replans_total, 1, "planned round it");
        let Activity::Traveling { path, .. } = &w.citizens[id].activity else { panic!("still walking") };
        assert!(!path.windows(2).any(|p| w.walk.crossing_between(p[0], p[1]) == Some(cr)), "not over that crosswalk");
        for _ in 0..300 {
            run(&mut w, 1);
            if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
                break;
            }
        }
        assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "got there");
        assert_eq!(w.peds.uses.get(&cr).map_or(0, |x| x.at_grade), 0, "never over the stuck crosswalk");
    }

    /// [r27-walkjam] At an unmarked crossing a driver standing there, held
    /// by others on it, keeps the walkers coming up back a few ticks; one
    /// who has stood `WALK_STUCK` goes (drivers this slow stop for someone
    /// stepping out). On Harvey's DC2 bikes standing in the road on such a
    /// crossing held the cars, and the walkers stood for the cars for good.
    #[test]
    fn a_walker_stuck_at_an_unmarked_crossing_goes() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_path(&[Vec2::new(0.0, 60.0), Vec2::new(0.0, 0.0)]);
        w.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, -60.0)]);
        // The path's crossing, unmarked (as over a short street between two
        // junctions on Harvey's DC2: nothing painted, nobody gives way).
        let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.length() < 3.0).expect("the path's crossing") as u32;
        w.walk.crossings[cr as usize].kind = CrossingKind::Informal;
        w.refresh_crossings_now();
        let (l, s) = w.peds.crossings[cr as usize].lanes[0];
        let car = w.traffic.spawn_car(CitizenId::default(), None, vec![l], (s - 5.0).max(0.0), s + 20.0, 0);
        let c = &mut w.traffic.cars[car];
        c.v = 0.0;
        c.stalled = 900.0;
        c.wait = crate::traffic::Wait::Yield;
        c.reason = crate::traffic::StopReason::Pedestrians { crossing: Some(cr) };
        let mut holds = std::collections::BTreeMap::new();
        holds.insert(l, vec![crate::traffic::Hold { s: s - 1.0, depth: 4.0, crossing: cr }]);
        w.traffic.peds.holds = holds;
        assert!(w.driver_held_by_crossing(cr), "the crossing holds the driver");
        let walker = Walker { caution: 0.5, ..Default::default() };
        let tick = w.clock.tick;
        let id = CitizenId::default();
        assert_eq!(w.may_cross(id, &walker, cr, tick - rule::JAM_WALK_THROUGH_TICKS, false), None, "just come up: lets the driver go");
        assert_eq!(w.may_cross(id, &walker, cr, tick - rule::WALK_STUCK_TICKS, false), Some(false), "stood there long: goes, lawfully");
    }

    #[test]
    fn walkers_keep_their_distance() {
        let mut w = town();
        quiet(&mut w);
        // Two groups along one pavement, one each way, all setting off together.
        let route = w.walk.route(Vec2::new(-250.0, -8.0), Vec2::new(-30.0, -8.0)).expect("a pavement route").0;
        let back: Vec<Vec2> = route.iter().rev().copied().collect();
        let ids: Vec<CitizenId> = w.citizens.keys().take(24).collect();
        for (n, &id) in ids.iter().enumerate() {
            let seed = w.citizens[id].seed;
            walker(&mut w, id, seed, if n % 2 == 0 { route.clone() } else { back.clone() });
        }
        let mut close: HashMap<(usize, usize), u32> = HashMap::new();
        let (mut worst, mut late_close) = (0, 0);
        for tick in 0..150 {
            run(&mut w, 1);
            let pos: Vec<Option<Vec2>> = ids.iter().map(|&id| matches!(w.citizens[id].activity, Activity::Traveling { .. }).then(|| w.citizens[id].pos)).collect();
            for i in 0..ids.len() {
                for j in i + 1..ids.len() {
                    let near = matches!((pos[i], pos[j]), (Some(p), Some(q)) if p.distance(q) < 0.5);
                    let e = close.entry((i, j)).or_insert(0);
                    *e = if near { *e + 1 } else { 0 };
                    worst = worst.max(*e);
                    if tick > 10 && *e > 2 {
                        late_close += 1;
                    }
                }
            }
        }
        // A dozen leaving one doorway at once take a few ticks to string out.
        assert!(worst <= 4, "two walkers stayed within 0.5 m of each other for {worst} ticks");
        assert!(late_close == 0, "walkers already strung out came within 0.5 m again for long: {late_close}");
        assert!(ids.iter().all(|&id| !matches!(w.citizens[id].activity, Activity::Traveling { .. })), "everyone got there");
    }

    /// [emergency] A dozen setting off together along one pavement spread
    /// across it and pass each other at their own pace, rather than filing
    /// along one line.
    #[test]
    fn a_crowd_spreads_out_and_overtakes_instead_of_walking_single_file() {
        let mut w = town();
        quiet(&mut w);
        w.place_old_midblock_crosswalks();
        let route = w.walk.route(Vec2::new(-250.0, -8.0), Vec2::new(-30.0, -8.0)).expect("a pavement route").0;
        let ids: Vec<CitizenId> = w.citizens.keys().take(12).collect();
        for &id in &ids {
            let seed = w.citizens[id].seed;
            walker(&mut w, id, seed, route.clone());
        }
        let order = |w: &World| -> Vec<(CitizenId, f32)> { ids.iter().filter(|&&id| matches!(w.citizens[id].activity, Activity::Traveling { .. })).map(|&id| (id, w.citizens[id].pos.x)).collect() };
        run(&mut w, 12);
        let early = order(&w);
        // Spread across the pavement: the walkers' offsets from its line.
        let ys: Vec<f32> = early.iter().map(|&(id, _)| w.citizens[id].pos.y).collect();
        let mean = ys.iter().sum::<f32>() / ys.len().max(1) as f32;
        let sd = (ys.iter().map(|y| (y - mean) * (y - mean)).sum::<f32>() / ys.len().max(1) as f32).sqrt();
        assert!(sd > 0.3, "spread across the pavement, not one line: sd {sd:.2} m");
        run(&mut w, 40);
        let late = order(&w);
        let ahead = |list: &[(CitizenId, f32)], a: CitizenId, b: CitizenId| {
            let (pa, pb) = (list.iter().find(|x| x.0 == a).map(|x| x.1), list.iter().find(|x| x.0 == b).map(|x| x.1));
            pa.zip(pb).map(|(x, y)| x > y)
        };
        let mut passed = 0;
        for &(a, _) in &early {
            for &(b, _) in &early {
                if let (Some(before), Some(after)) = (ahead(&early, a, b), ahead(&late, a, b)) {
                    passed += (!before && after) as u32;
                }
            }
        }
        assert!(passed > 0, "faster walkers overtook slower ones");
    }

    /// [emergency] With the walk light on and a car standing across the
    /// crossing, a walker goes round its end, not through it.
    #[test]
    fn walkers_weave_round_a_car_standing_on_the_crossing() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, ..) = crosswalk(&w);
        let (lane, s) = w.peds.crossings[cr as usize].lanes[0];
        let car = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s + 3.0, s + 3.5, 0);
        w.traffic.step(0.1, 1);
        let c = &w.traffic.cars[car];
        let fwd = Vec2::from_angle(c.heading);
        let middle = c.pos - fwd * c.length() * 0.5;
        let cars = super::beside_cars::CarBodies::of(&w.traffic);
        let q = cars.step_around(middle + Vec2::new(-fwd.y, fwd.x) * 0.3, |_| true);
        assert!((q - middle).dot(fwd).abs() >= c.length() * 0.5 + 0.4, "stepped out past the car's end: {q} from {middle}");
    }

    /// [r45-crowd] Sixteen people, four of them wheeling a bike, get the walk
    /// light with a car standing on the crosswalk: they go around its end, each
    /// in a place of their own. (At hk_d40 (780,-573) they all went past the
    /// bumper on one line; who wheeled a bike went through the car.)
    #[test]
    fn a_crowd_goes_around_a_car_on_the_crosswalk_side_by_side() {
        around_a_car(false);
    }

    /// [r45-crowd] And around one parked on it (they went through those).
    #[test]
    fn a_crowd_goes_around_a_car_parked_on_the_crosswalk() {
        around_a_car(true);
    }

    fn around_a_car(parked: bool) {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, k, ap, a, b) = crosswalk(&w);
        until_dont_walk(&mut w, k, ap);
        let ids = crate::world::test_util::more_people(&mut w, 16);
        let calm = seeds(|c, _| c > 0.85, 16);
        for (n, &id) in ids.iter().enumerate() {
            walker(&mut w, id, calm[n], if n % 4 == 3 { vec![b, a] } else { vec![a, b] });
            if n % 4 == 1 {
                w.citizens[id].mode = TravelMode::Bike;
            }
        }
        // Its middle, the way it faces and half its length.
        let place: Box<dyn Fn(&World) -> (Vec2, Vec2, f32)> = if parked {
            let (seg, mid) = (w.walk.crossings[cr as usize].segment, w.walk.crossings[cr as usize].mid);
            let (k, (pos, heading)) = (0..2).map(|k| (k, w.squeeze_pose(seg, 0, k))).min_by(|x, y| x.1 .0.distance(mid).total_cmp(&y.1 .0.distance(mid))).unwrap();
            let fwd = Vec2::from_angle(heading);
            assert!((mid - pos).dot(fwd).abs() < 2.4, "it is parked on the crosswalk");
            let spot = crate::vehicle::ParkSpot { kind: crate::vehicle::ParkKind::Overflow, segment: Some(seg), slot: crate::world::cars::SQUEEZE_SLOT + k, pos, heading, ..Default::default() };
            let car = w.vehicles.cars.insert(crate::vehicle::OwnedCar { owner: CitizenId::default(), model: Default::default(), place: crate::vehicle::CarPlace::Parked(spot), color: 0, since: 0, spare: false, usual: false, dealer: None });
            w.park_at(car, spot);
            Box::new(move |_| (pos, fwd, 2.4))
        } else {
            let (lane, s) = w.peds.crossings[cr as usize].lanes[0];
            let car = w.traffic.spawn_car(CitizenId::default(), None, vec![lane], s + 3.0, s + 3.5, 0);
            w.traffic.cars[car].hold = 1e6;
            Box::new(move |w| {
                let c = &w.traffic.cars[car];
                let (fwd, half) = (Vec2::from_angle(c.heading), c.length() * 0.5);
                (c.pos - fwd * half, fwd, half)
            })
        };
        let (mut wove, mut wheeled, mut stacked, mut guard) = (0, 0, 0, 0);
        while ids.iter().any(|&id| w.citizens[id].activity.is_traveling()) && guard < 200 {
            run(&mut w, 1);
            guard += 1;
            let side = |id: CitizenId| w.peds.walkers.get(&id).filter(|x| x.crossing.is_some()).map(|x| x.side).or_else(|| w.peds.riders.get(&id)?.on_foot);
            let here: Vec<CitizenId> = ids.iter().copied().filter(|&id| side(id).is_some_and(|s| s.abs() > CROSSWALK_HALF + 0.4)).collect();
            wove += here.len();
            wheeled += here.iter().filter(|&&id| w.citizens[id].mode == TravelMode::Bike).count();
            stacked += crate::world::test_util::inside_each_other(&w, &here);
            // Nor do they walk through it from one tick to the next.
            let cars = crate::rider_pose::road_cars(&w);
            let (middle, fwd, half) = place(&w);
            // (Who rides on from there is out of this.)
            let rides_on = |id: &&CitizenId| w.citizens[**id].mode == TravelMode::Bike && !matches!(&w.citizens[**id].activity, Activity::Traveling { path, .. } if path[..] == [a, b] || path[..] == [b, a]);
            for (id, k) in ids.iter().filter(|id| !rides_on(id)).flat_map(|id| (0..=20).map(move |k| (id, k))) {
                let p = crate::rider_pose::drawn_among(&w, *id, &w.citizens[*id], &cars, k as f32 / 20.0).pos;
                let rel = p - middle;
                let (along, aside, c) = (rel.dot(fwd), rel.dot(fwd.perp()), &w.citizens[*id]);
                assert!(along.abs() > half || aside.abs() > 0.8, "minute {guard}: {id:?} is drawn in the car, {along:.2} m along and {aside:.2} m aside, {k}/20 of the way from {} to {} by {:?}: {:?} {:?}", c.prev_pos - middle, c.pos - middle, c.mode, c.activity, w.peds.walkers.get(id));
            }
        }
        assert!(guard < 200, "everybody got over");
        // (One parked is in the way of fewer: of those who end a minute at the curb.)
        assert!(if parked { wove >= 2 } else { wove >= 6 && wheeled >= 1 }, "around the car: {wove}, {wheeled} of them with a bike");
        assert!(stacked * 4 <= wove, "{stacked} pairs inside each other of {wove} around the car");
    }

    #[test]
    fn walking_is_deterministic() {
        let trace = || {
            let mut w = town();
            run(&mut w, 300);
            let mut h: Vec<(u32, u32)> = w.citizens.values().map(|c| (c.pos.x.to_bits(), c.pos.y.to_bits())).collect();
            h.push((w.peds.jaywalks_total as u32, w.peds.near_misses_total as u32));
            h
        };
        assert_eq!(trace(), trace());
    }

    /// [r45-crowd] Two crossings start at one corner, some people wait there
    /// for a cab and riders stand at the line beside it: everybody who waits
    /// has a place of their own, on the sidewalk, off the lots and out of the
    /// road, and keeps it until they go or room opens nearer the crossing.
    #[test]
    fn everybody_who_waits_at_a_corner_has_a_place_of_their_own() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (cr, k, ap, a, b) = crosswalk(&w);
        let ends = |w: &World, c: u32| (w.walk.nodes[w.walk.crossings[c as usize].a as usize].pos, w.walk.nodes[w.walk.crossings[c as usize].b as usize].pos);
        let (a2, b2) = (0..w.walk.crossings.len() as u32)
            .filter(|&c| c != cr && w.walk.crossings[c as usize].marked())
            .flat_map(|c| [ends(&w, c), (ends(&w, c).1, ends(&w, c).0)])
            .min_by(|x, y| x.0.distance(a).total_cmp(&y.0.distance(a)))
            .expect("another crosswalk at the corner");
        assert!(a.distance(a2) < 6.0, "the two start at one corner: {a} {a2}");
        until_dont_walk(&mut w, k, ap);
        let ids: Vec<CitizenId> = w.citizens.keys().take(24).collect();
        let calm = seeds(|c, _| c > 0.85, 24);
        for (n, &id) in ids.iter().enumerate() {
            match n % 4 {
                0 | 1 => walker(&mut w, id, calm[n], vec![a, b]),
                2 => walker(&mut w, id, calm[n], vec![a2, b2]),
                _ => {
                    let at = (a + a2) * 0.5;
                    let c = &mut w.citizens[id];
                    (c.inside, c.pos, c.prev_pos, c.activity) = (None, at, at, Activity::Waiting { at });
                }
            }
        }
        let mut last: HashMap<CitizenId, Vec2> = HashMap::new();
        let (mut most, mut moved) = (0, 0);
        for _ in 0..40 {
            run(&mut w, 1);
            let stood: Vec<(CitizenId, Vec2)> = ids.iter().filter(|id| matches!(w.citizens[**id].activity, Activity::Waiting { .. }) || w.peds.walkers.get(id).is_some_and(|x| x.waiting.is_some())).map(|id| (*id, w.citizens[*id].pos)).collect();
            most = most.max(stood.len());
            for (n, &(id, p)) in stood.iter().enumerate() {
                for &(o, q) in &stood[..n] {
                    assert!(p.distance(q) >= crate::standing::STAND_SPACE - 0.03, "{id:?} at {p} stands inside {o:?} at {q}");
                }
                assert!(!w.roads.on_asphalt(p), "{id:?} stands in the road at {p}");
                assert!(!w.lots.values().any(|l| crate::geom::point_in_polygon(p, &l.polygon)), "{id:?} stands on a lot at {p}");
                if last.get(&id).is_some_and(|q| q.distance(p) > 0.01) {
                    moved += 1;
                }
            }
            last = stood.into_iter().collect();
        }
        // (Six of them had the other light, and went.)
        assert!(most >= 18, "they waited there together: {most}");
        assert!(moved <= 6, "each keeps their place: {moved} changes of place");
    }

    /// [r45-crowd] Eight people come to a curb one a minute, the last of them
    /// first in the tick: nobody takes the place of who came before them.
    #[test]
    fn the_next_to_come_takes_no_place_that_is_taken() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (_, k, ap, a, b) = crosswalk(&w);
        until_dont_walk(&mut w, k, ap);
        let ids: Vec<CitizenId> = w.citizens.keys().take(8).collect();
        let calm = seeds(|c, _| c > 0.85, 1)[0];
        let along = (a - b).normalize().perp();
        let out = if w.roads.on_asphalt(a + along * 30.0) { -along } else { along };
        let minute = w.config.walk_speed;
        for (n, &id) in ids.iter().rev().enumerate() {
            walker(&mut w, id, calm, vec![a + out * (2.0 + minute * n as f32), a, b]);
        }
        let mut most = 0;
        for t in 0..12 {
            run(&mut w, 1);
            let stood: Vec<Vec2> = ids.iter().filter(|id| w.peds.walkers.get(id).is_some_and(|x| x.waiting.is_some())).map(|id| w.citizens[*id].pos).collect();
            most = most.max(stood.len());
            for (n, p) in stood.iter().enumerate() {
                for q in &stood[..n] {
                    assert!(p.distance(*q) >= crate::standing::STAND_SPACE - 0.03, "minute {t}: one at {p} inside one at {q}");
                }
            }
        }
        assert!(most >= 3, "they waited there together: {most}");
    }

    /// [r45-crowd] The player takes a street away while people are out on it on
    /// the last leg of their stroll. (The number of its crossing was kept, past
    /// the end of the list now: the next tick crashed.)
    #[test]
    fn a_street_goes_while_a_stroll_ends_over_it() {
        let mut w = town();
        quiet(&mut w);
        let street = w.add_road(&[Vec2::new(200.0, 0.0), Vec2::new(200.0, 260.0)], 1, 1);
        run(&mut w, 2);
        // (The street built last has the last crossings.)
        let over_it = |c: &crate::walk::Crossing| w.roads.segment(c.segment).way == Some(street.0);
        let cr = (0..w.walk.crossings.len()).rev().find(|&k| over_it(&w.walk.crossings[k])).expect("a crossing over the street");
        let (n, c) = (w.walk.crossings.len(), &w.walk.crossings[cr]);
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        let ids: Vec<CitizenId> = w.citizens.keys().take(6).collect();
        for (k, &id) in ids.iter().enumerate() {
            walker(&mut w, id, 77 + k as u64, vec![a, b]);
        }
        let on_it = |w: &World| ids.iter().filter(|id| w.peds.walkers.get(id).is_some_and(|x| x.crossing == Some((cr as u32, 1)))).count();
        for _ in 0..60 {
            run(&mut w, 1);
            if on_it(&w) > 0 {
                break;
            }
        }
        assert!(on_it(&w) > 0, "somebody is out on it");
        w.start_project();
        w.remove_gesture(street);
        w.implement();
        assert!(w.walk.crossings.len() < n && cr >= w.walk.crossings.len(), "the crossing is gone from the end of the list: {cr} of {n}, now {}", w.walk.crossings.len());
        run(&mut w, 1);
        assert!(ids.iter().all(|id| w.peds.walkers.get(id).is_none_or(|x| x.crossing.is_none())), "nobody is on a crossing that is not there");
        run(&mut w, 20);
        assert!(ids.iter().all(|id| !w.citizens[*id].activity.is_traveling()), "they got to the end of their stroll");
    }

    /// [r45-crowd] Two hundred people turned away at one door stand along the
    /// sidewalk on both sides of it, each in a place of their own. (With all
    /// the ground within 6 m taken the rest stood on the one point.)
    #[test]
    fn a_crowd_at_one_door_stands_further_along_the_sidewalk() {
        let mut w = town();
        quiet(&mut w);
        let ids = crate::world::test_util::more_people(&mut w, 200);
        let at = Vec2::new(150.0, 5.0 + 0.5 * crate::zoning::SIDEWALK);
        for &id in &ids {
            let c = &mut w.citizens[id];
            (c.inside, c.pos, c.prev_pos, c.activity, c.next_decision_tick) = (None, at, at, Activity::Idle, u64::MAX);
        }
        run(&mut w, 2);
        let at: Vec<Vec2> = ids.iter().map(|&id| w.citizens[id].pos).collect();
        for (n, p) in at.iter().enumerate() {
            assert!(!w.roads.on_asphalt(*p), "one stands in the road at {p}");
            for q in &at[..n] {
                assert!(p.distance(*q) >= crate::standing::STAND_SPACE - 0.03, "one at {p} inside one at {q}");
            }
        }
    }

    /// [r45-crowd] Up on a viaduct people stand on its sidewalk, whatever is
    /// built under it. (Over a park nowhere was good enough, and five people
    /// on big82's stood 9 m from a crossing there for up to six hours.)
    #[test]
    fn people_on_a_viaduct_stand_on_its_sidewalk_over_whatever_is_below() {
        let mut w = town();
        quiet(&mut w);
        let y = 400.0;
        let points = [-190.0, -100.0, 0.0, 100.0, 190.0].map(|x| Vec2::new(x, y)).to_vec();
        w.project = None;
        w.add_gesture(Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: crate::roads::RoadKind::Street, elevation: vec![0.0, 8.0, 8.0, 8.0, 0.0], car_only: None });
        w.implement();
        run(&mut w, 1);
        let mut below = w.lots.values().next().expect("a lot").clone();
        below.polygon = vec![Vec2::new(-40.0, y - 30.0), Vec2::new(40.0, y - 30.0), Vec2::new(40.0, y + 30.0), Vec2::new(-40.0, y + 30.0)];
        w.lots.insert(below);
        let sid = w.roads.nearest_street(Vec2::new(10.0, y)).expect("the viaduct").0;
        let half = w.roads.segment(sid).half_width();
        let at = Vec2::new(10.0, y + half + 0.55 * crate::zoning::SIDEWALK);
        let ids: Vec<CitizenId> = w.citizens.keys().take(15).collect();
        for &id in &ids {
            let c = &mut w.citizens[id];
            (c.inside, c.pos, c.prev_pos, c.up, c.activity) = (None, at, at, 8.0, Activity::Waiting { at });
        }
        run(&mut w, 2);
        for (n, id) in ids.iter().enumerate() {
            let p = w.citizens[*id].pos;
            assert!((half..half + crate::zoning::SIDEWALK).contains(&(p.y - y)) && p.distance(at) < 6.0, "on the sidewalk up there, by {at}: {p}");
            for o in &ids[..n] {
                assert!(p.distance(w.citizens[*o].pos) >= crate::standing::STAND_SPACE - 0.03, "one inside another at {p}");
            }
        }
    }

    /// [r45-crowd] Where there is no room to wait by a crosswalk's end (a lot
    /// all around it here) people wait further back, and walk up to it when
    /// it is clear: nobody waits there for good.
    #[test]
    fn who_waits_far_back_from_a_crossing_walks_up_and_goes() {
        let mut w = town();
        quiet(&mut w);
        run(&mut w, 1);
        let (_, k, ap, a, b) = crosswalk(&w);
        let along = (a - b).normalize().perp();
        let out = if w.roads.on_asphalt(a + along * 30.0) { -along } else { along };
        // (Up to a hand's width from their way, before and behind it.)
        let (toward, r) = ((b - a).normalize(), 7.0);
        for side in [toward, -toward] {
            let mut yard = w.lots.values().next().expect("a lot").clone();
            yard.polygon = vec![a + side * 0.2 - along * r, a + side * 0.2 + along * r, a + side * r + along * r, a + side * r - along * r];
            w.lots.insert(yard);
        }
        until_dont_walk(&mut w, k, ap);
        let id = w.citizens.keys().next().unwrap();
        let calm = seeds(|c, _| c > 0.85, 1)[0];
        walker(&mut w, id, calm, vec![a + out * (r + 2.0), a, b]);
        let mut back = 0.0f32;
        let over = (0..60).find(|_| {
            run(&mut w, 1);
            if w.peds.walkers.get(&id).is_some_and(|x| x.waiting.is_some()) {
                back = back.max(w.citizens[id].pos.distance(a));
            }
            !w.citizens[id].activity.is_traveling()
        });
        assert!(back > 6.0, "they waited out of the yard: {back} m back");
        assert!(over.is_some(), "still there: {}", w.citizens[id].pos);
    }

    /// [r45-crowd] On a path up on a deck whoever stops stands along its
    /// railings, in a place of their own (at island city (-268,839) fifteen
    /// people stood on one point).
    #[test]
    fn people_on_a_raised_path_stand_along_its_railings() {
        let mut w = town();
        quiet(&mut w);
        let y = 400.0;
        let points = [-90.0, -40.0, 40.0, 90.0].map(|x| Vec2::new(x, y)).to_vec();
        w.project = None;
        w.add_gesture(Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: crate::roads::RoadKind::Path, elevation: vec![0.0, 7.0, 7.0, 0.0], car_only: None });
        w.implement();
        run(&mut w, 1);
        let at = Vec2::new(3.0, y);
        let (sid, t, _) = w.roads.nearest_where(at, |s| s.kind == crate::roads::RoadKind::Path).expect("the path");
        let up = w.roads.segment_level(sid, t);
        assert!(up > 6.0, "up on its deck: {up}");
        let ids: Vec<CitizenId> = w.citizens.keys().take(15).collect();
        for &id in &ids {
            let c = &mut w.citizens[id];
            (c.inside, c.pos, c.prev_pos, c.up, c.activity) = (None, at, at, up, Activity::Waiting { at });
        }
        run(&mut w, 2);
        for (n, id) in ids.iter().enumerate() {
            let p = w.citizens[*id].pos;
            let off = (p.y - y).abs();
            assert!((0.5 * crate::roads::PATH_HALF_WIDTH..crate::roads::PATH_HALF_WIDTH - 0.25).contains(&off), "beside a railing: {off} m off the middle");
            for o in &ids[..n] {
                assert!(p.distance(w.citizens[*o].pos) >= crate::standing::STAND_SPACE - 0.03, "one inside another at {p}");
            }
        }
    }
}

#[cfg(test)]
mod ridden_tests {
    use super::*;

    /// [r44-tick] Those behind read a rider's place from the snapshot:
    /// where it stood until it has ridden, where it rode to after, and
    /// where it is if it arrived and is off on the next trip from another
    /// spot the same tick.
    #[test]
    fn a_rider_is_seen_where_it_is_after_its_ride() {
        let mut w = World::new(crate::WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        let mut minds = crate::mind::IdleMind;
        for _ in 0..30_000 {
            if w.citizens.len() >= 3 {
                break;
            }
            w.tick(&mut minds);
        }
        let ids: Vec<CitizenId> = w.citizens.keys().take(2).collect();
        for (k, &id) in ids.iter().enumerate() {
            let at = Vec2::new(k as f32 * 3.0, 0.0);
            let c = w.citizens.get_mut(id).unwrap();
            (c.mode, c.pos, c.prev_pos, c.inside) = (TravelMode::Bike, at, at, None);
            c.activity = Activity::Traveling { path: vec![at, at + Vec2::X * 90.0], idx: 1, to: None, purpose: crate::citizens::Purpose::Wander };
        }
        let mut feet = w.feet_begin();
        // (Found where it is now, by whoever comes up behind it.)
        let seen = |f: &Feet, id| {
            let r = *f.riding.get(f.riders[id].1).unwrap();
            assert!(f.was(id).is_some_and(|s| s.id == id) && f.riding.any(r.now, r.now, |o| o.was.id == id));
            (r.ridden, r.now)
        };
        assert_eq!(seen(&feet, ids[0]), (false, Vec2::ZERO));
        feet.moved_to(ids[0], Vec2::new(5.0, 5.0));
        assert_eq!(seen(&feet, ids[0]), (false, Vec2::ZERO), "not ridden yet: as at the start of the tick");
        feet.rode(ids[0], Vec2::new(4.0, 0.0), Some(1));
        assert!(feet.has_ridden(ids[0]) && !feet.has_ridden(ids[1]));
        assert_eq!(seen(&feet, ids[0]), (true, Vec2::new(4.0, 0.0)));
        feet.moved_to(ids[0], Vec2::new(40.0, 7.0));
        assert_eq!(seen(&feet, ids[0]), (true, Vec2::new(40.0, 7.0)), "off again from elsewhere");
        assert_eq!(seen(&feet, ids[1]), (false, Vec2::new(3.0, 0.0)));
        // Taken along on someone else's turn, from yet another spot.
        w.citizens[ids[0]].pos = Vec2::new(60.0, 9.0);
        let home = w.citizens[ids[1]].home;
        w.travel_to(ids[0], home, crate::citizens::Purpose::Home);
        w.see_sent_off(&mut feet);
        assert_eq!(seen(&feet, ids[0]), (true, w.citizens[ids[0]].pos), "taken along by a friend");
    }
}
