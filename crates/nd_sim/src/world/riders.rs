//! [cyclists] Bikes and the rules of the road. A cyclist rides the road
//! shoulder (`route_path`), so along a street it is a vehicle: at a
//! signalised junction it stops at its own approach's stop line (before the
//! crosswalk) while that approach has red, never inside the junction, and
//! once in a junction it clears it ([r27-crossings], Harvey's flags 17 and
//! 19); it gives way to walkers on a crossing in its line; waiting riders
//! queue a bike's length apart. Where a bike leaves a footpath straight
//! across a street it crosses like a walker, by the one foot-crossing rule
//! (`crossing_rule::crossing_decision`): the walk light, a push button, a
//! gap at a zebra, and drivers stop for it while it is in their lane.
//!
//! Running a red is a rare offence (`RED_RUN_SHARE` of the temperament
//! walkers have, `pedestrians::jaywalk_chance`), and never into moving
//! traffic; the cautious, the old and children never do. Decisions draw
//! from `hash01`, never the world's random stream.
//!
//! The crossings a rider meets are found geometrically from the walk
//! graph's crossings (`Pedestrians::cross_grid`), so the bike's path needs
//! no extra state and a reload changes nothing but who is mid-wait.

use super::pedestrians::Feet;
use super::*;
use crate::citizens::driver_traits;
use crate::crossing_rule::{gap_needed, Crosser, Decision};
use crate::pedestrians::{hash01, jaywalk_chance, Rider};
use crate::walk::{CrossingKind, CROSSWALK_HALF};

/// How far beyond this tick's ride a cyclist looks for a crossing, metres.
const LOOK_AHEAD: f32 = 6.0;
/// A cyclist waiting at a red or for a walker stops this far short of the
/// zebra's near edge.
const STOP_SHORT: f32 = 1.0;
/// Riding along a street when the bike's heading is within about 45
/// degrees of it; across it when more than 60 degrees off.
const ALONG: f32 = 0.7;
const ACROSS: f32 = 0.5;
/// [r1-roads] Most metres more than the street's width a ride round a ring
/// of footbridge decks may take (`bike_over_footbridges`).
const RING_DETOUR: f32 = 90.0;
/// [r4-hunger] Ticks a rider riding along a street gives way to walkers on
/// a zebra that never empties before wheeling through among them (a road
/// rule: a rider crossing a street as a walker keeps `crossing_rule`'s).
const RIDER_YIELD_PATIENCE_TICKS: u64 = 5;
/// [r27-walkjam] Riding along a street over a zebra, a rider gives way to
/// walkers out on it within this many metres of its own line (the lane it
/// rides in), not to the whole crossing: a zebra over Signal Circus, eight
/// lanes wide, had someone on it (or waiting at its kerb) every tick, and
/// 99 riders stood behind it on Harvey's DC2.
const YIELD_REACH: f32 = 2.5;
/// [r27-walkjam] Two crossings over one street this close (a crosswalk a
/// footbridge closed and the one laid beside it) are one place to a rider
/// crossing the street: only the open one counts.
const TWIN_REACH: f32 = 4.0;
/// A bold rider rolls the dice on a red once per this many ticks.
const RED_ROLL_TICKS: u64 = 5;
/// [r27-crossings] Cyclists obey the signals (Harvey, flag 17: "bikes need
/// to follow the traffic rules also"; 2,193 red lights run in a day on his
/// DC2): running one is a rare offence, this share of a rider's boldness
/// (`jaywalk_chance`) per roll...
const RED_RUN_SHARE: f32 = 0.02;
/// ...and never into moving traffic: only with no moving vehicle coming
/// over the junction for this many seconds.
const RED_RUN_CLEAR_S: f32 = 20.0;
/// Salt of a rider's red-light dice, apart from a walker's.
const RED_SALT: u64 = 0xb1cc;
/// [r14-photofix] A rider keeps this far behind the bike ahead (a bike's
/// length and a little), metres.
pub(super) const FOLLOW_GAP: f32 = 2.5;
/// [r14-photofix] Ticks a rider waits behind the bike ahead before going
/// round it, and ticks it then rides on ignoring the gap. [r18-bikes] Not
/// counted in a queue at a stop (`Rider::queue`), so shorter: 25 ticks (a
/// long red) held every rider behind one stopped anywhere for 100 s.
pub(super) const GAP_PATIENCE: u16 = 6;
/// [r18-bikes] A queue longer than this (a ring of riders each queued
/// behind the next, which would count up for good) is no queue: its riders
/// go round as when held for no reason.
const MAX_QUEUE: u16 = 120;
/// [r18-bikes] Ticks a rider waits its turn in a queue at a stop before
/// going round after all (a light that serves it, at last, is shorter;
/// the queue's head may wait at a zebra or a light that never clears).
const QUEUE_PATIENCE: u16 = 30;
/// [r18-bikes] A rider waiting at a stop this long (a red no green
/// follows, a zebra that never empties) heads no queue: those behind go
/// round it, ticks (about three minutes).
pub(super) const QUEUE_HEAD_TICKS: u64 = 45;
const PASS_TICKS: u16 = 3;
/// [r14-photofix] Riders within this of each other across the line are on
/// the same line, metres.
const FOLLOW_LANE: f32 = 0.9;
/// [r14-photofix] Closer than this ahead, a rider with a higher id is not
/// waited for (`room_ahead`), metres.
const NEAR: f32 = 1.5;
/// [r18-bikes] A rider this far above (or below) the street is on a walk
/// way's stairs, deck or tunnel, wheeling the bike among the walkers.
const ON_WALKWAY: f32 = 0.3;
/// [r18-bikes] How far from a slip road's junction with the streets its
/// mouth reaches (`slip_mouth`), metres.
const SLIP_MOUTH: f32 = 25.0;
/// [r27-crossings] Don't block the box (flag 19: "bikers are just paused in
/// the middle of the road"): a rider enters a junction only with room to
/// stand clear of it on the far side, past the crosswalk there and a bike's
/// length (`room_past_junction`). How far along its ride it looks for the
/// far side, metres.
const BOX_LOOK_M: f32 = 70.0;
/// [r27-crossings] A rider moving up a queue at most this far in a tick
/// is still standing in it (`Rider::stood_since`), metres.
const STAND_INCH_M: f32 = FOLLOW_GAP + 0.5;
/// How far past a junction's box a rider about to enter it looks for
/// riders standing (a queue reaching back), metres.
const LANDING_LOOK_M: f32 = 40.0;
/// Ticks a rider waits at the stop line for room past the junction before
/// going in anyway (a ring of queues each waiting for the next would
/// otherwise stand for good).
const BOX_PATIENCE_TICKS: u64 = 6;
/// [r27-crossings] The advance stop box (bike box) at a signalled
/// junction's stop line: riders waiting there spread across the car lane in
/// front of the cars, in columns this far apart (two places abreast each, so
/// riders stand 0.8 m apart side by side), metres...
const BIKE_BOX_COLUMN_M: f32 = 2.0 * crate::rider_pose::ABREAST;
/// ...in up to this many columns beside the bike line (one per car lane the
/// approach has, so a narrow street has none)...
const BIKE_BOX_COLUMNS: u8 = 2;
/// ...and this many rows deep.
const BIKE_BOX_ROWS: u8 = 2;
/// [r27-crossings] A two-stage left turn (turning across the traffic) at a
/// signalled junction where either street has at least this many lanes
/// (both ways together): over on the way in's green to the turn box, then
/// on with the way out's traffic on its green, as in Berlin and Montreal.
const TWO_STAGE_LANES: u8 = 6;
/// The turn box stands this far to the kerb side of the way in's bike line
/// (on the way out's), clear of the riders going straight on, metres.
pub(in crate::world) const TURN_BOX_SHIFT_M: f32 = 1.2;
/// Ticks a rider waits in a turn box at most before going on anyway.
const TURN_BOX_PATIENCE_TICKS: u64 = 10;
/// A turn box lies in the junction's corner, up to this much further out
/// than its nearest crosswalk's inner edge, metres.
const TURN_BOX_REACH_M: f32 = 4.0;

/// [r18-motion] Which of the two places abreast a rider keeps to on its
/// line (0 or 1, by its id; the other one once it has gone round one
/// stopped ahead, `Rider::lane`): riders keep
/// the following gap only behind one in their own place. In single file a
/// line carried at most one rider every `FOLLOW_GAP` (seven a tick), and at
/// Harvey's junction (-445,381) fifteen a tick came through at midnight
/// from three paths merging into one: the line jammed for good and the
/// riders at its back ran out of patience and rode through it, in pulses.
/// Two abreast, as cyclists ride, it carries twice as many and a rider
/// going round one stopped does so beside it (drawn there,
/// `rider_pose::lane_offset`).
pub(crate) fn bike_slot(id: CitizenId, lane: u8) -> u8 {
    let k = slotmap::Key::data(&id).as_ffi();
    (crate::hash::finish(k ^ 0x51A7_AB1E) & 1) as u8 ^ (lane & 1)
}

impl World {
    /// [r18-motion] The place abreast a rider rides in now (`bike_slot`).
    pub fn rider_slot(&self, id: CitizenId) -> u8 {
        bike_slot(id, self.peds.riders.get(&id).map_or(0, |r| r.lane))
    }
}

/// What a rider found ahead: stop `at` metres along the ride, waiting at
/// crossing `cr`.
struct Stop {
    at: f32,
    cr: u32,
    /// [r27-crossings] Metres toward the middle of the road the rider
    /// stands at the stop: a place in the bike box (`BIKE_BOX_COLUMN_M`).
    side: f32,
    /// Columns of bike box this stop has (0: none).
    box_cols: u8,
}

/// `p` hit along the ray `o + d * t`, `t` in `[0, reach]`, by the segment
/// `a..b` (with a little slack at its ends): `t` if so.
fn ray_hits(o: Vec2, d: Vec2, reach: f32, a: Vec2, b: Vec2) -> Option<f32> {
    let e = b - a;
    let denom = d.perp_dot(e);
    if denom.abs() < 1e-6 {
        return None;
    }
    let w = a - o;
    let t = w.perp_dot(e) / denom;
    let u = w.perp_dot(d) / denom;
    (t >= -CROSSWALK_HALF - 0.5 && t <= reach && (-0.15..=1.15).contains(&u)).then_some(t)
}

impl World {
    /// [trip-review] Is a rider at `at` heading `dir` riding along one of
    /// the other streets at crossing `c`'s junction, on its carriageway
    /// (within its half width of its middle, within about 35 degrees of its
    /// line)? Then the crosswalk over the side arm they pass the mouth of
    /// is not theirs: they ride on through the junction as traffic. Taken
    /// for a footpath's line over that arm, Harvey's cyclists riding down a
    /// curving one-way street were sent up the stairs of the footbridge
    /// over a side street and back down onto the street they had left
    /// (`bike_over_footbridges`), or stopped at a side street's zebra for
    /// a gap as a walker would (`rider_stop`).
    fn rides_along_street(&self, c: &crate::walk::Crossing, at: Vec2, dir: Vec2) -> bool {
        let Some(node) = c.node else { return false };
        self.roads.streets_at(node).any(|s| {
            if s == c.segment {
                return false;
            }
            let (s0, s1) = self.roads.segment_points(s);
            let sd = (s1 - s0).normalize_or_zero();
            dir.dot(sd).abs() > 0.82 && crate::geom::project_on_segment(at, s0, s1).1.distance(at) < self.roads.segment(s).half_width() + 0.5
        })
    }

    /// [r18-bikes] Is crossing `c` over a slip road (or other way for
    /// traffic only) at its mouth, within `SLIP_MOUTH` of the junction it
    /// meets the streets at? A rider riding along the street goes through
    /// that junction as traffic, past the slip road's end. Harvey's flag 4:
    /// the ring of footbridges over a slip road's last metres sent every
    /// rider on the street by it past the stairs, back to their foot, up,
    /// over the ring and down again behind, wheeling at a walk: 170 riders
    /// queued there.
    fn slip_mouth(&self, c: &crate::walk::Crossing) -> bool {
        let Some(s) = self.roads.try_segment(c.segment) else { return false };
        if s.walkable() || s.is_rail() {
            return false;
        }
        [s.a, s.b].into_iter().any(|n| {
            let node = self.roads.node(n);
            node.pos.distance(c.mid) < SLIP_MOUTH && self.roads.streets_at(n).any(|o| self.roads.segment(o).walkable())
        })
    }

    /// [walk-crossings] A bike's path that goes straight over a street
    /// where a footbridge replaced the crossing goes over the bridge
    /// instead: up the stairs at the near end (wheeling the bike, at a
    /// walk: `step_rider`), over the deck and down the far side. The bridge's
    /// points are the walk graph's own, so the rider is drawn up there.
    /// [r1-roads] A bridge joined at a corner deck to the next one (a ring
    /// of decks round a junction, no stairs at that end) is ridden as the
    /// walkers go: over the ring and down the nearest stairs, by the walk
    /// graph (it used to be left out, and the bikes crossed at grade under
    /// it). A path already over a bridge is left as it is, so this may run
    /// again on the rest of a ride (`step_rider`, after the bridges change).
    pub(super) fn bike_over_footbridges(&self, path: &mut Vec<Vec2>) {
        if self.walk.footbridges.is_empty() || path.len() < 2 {
            return;
        }
        // Arc length at each vertex.
        let mut arc = vec![0.0f32; path.len()];
        for i in 1..path.len() {
            arc[i] = arc[i - 1] + path[i - 1].distance(path[i]);
        }
        // (arc position, half the street's width with its pavements, the
        // bridge's points in the order ridden)
        let mut hits: Vec<(f32, f32, Vec<Vec2>)> = Vec::new();
        // [r5-fixes] The point on the leg ridden `p`..`q` abreast of `x`.
        let abreast = |x: Vec2, p: Vec2, q: Vec2| crate::geom::project_on_segment(x, p, q).1;
        // [r16-speed] The ride's box, a little wider than the 3 m a leg
        // must pass the crossing within: a bridge outside it cannot be hit
        // (skipping it changes nothing). Every rider checked every bridge
        // against every leg whenever the walk graph changed: 120 ms in
        // one tick on Harvey's 17,000-person city.
        let (mut lo, mut hi) = (path[0], path[0]);
        for p in path.iter() {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let (lo, hi) = (lo - Vec2::splat(3.5), hi + Vec2::splat(3.5));
        for f in &self.walk.footbridges {
            let Some(c) = self.walk.crossings.get(f.crossing as usize) else { continue };
            if c.mid.x < lo.x || c.mid.y < lo.y || c.mid.x > hi.x || c.mid.y > hi.y {
                continue;
            }
            if path.iter().any(|p| f.top.contains(p)) {
                continue;
            }
            if !c.closed || self.roads.try_segment(c.segment).is_none() {
                continue;
            }
            if self.slip_mouth(c) {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(c.segment);
            let sdir = (s1 - s0).normalize_or_zero();
            let (a, b) = (self.walk.nodes[c.a as usize].pos, self.walk.nodes[c.b as usize].pos);
            let half = a.distance(b) * 0.5 + 1.0;
            for i in 1..path.len() {
                let (p, q) = (path[i - 1], path[i]);
                let len = p.distance(q);
                if len < 0.3 {
                    continue;
                }
                // [r25-roadfix] (A1) A leg of the walkers' way, spliced in
                // over an earlier bridge (round a ring of decks it can run
                // along a pavement over a short street), is ridden as the
                // walkers go. Taken for a crossing, a joined bridge (whose
                // tops the walkers' way does not pass) was spliced in again
                // every time the ride was fitted to the bridges (a load, a
                // new bridge, any change to the walk graph): Harvey's riders
                // at Cinder Circus went round its decks three times, down
                // and over the street at grade between.
                if self.leg_on_walk_graph(p, q) {
                    continue;
                }
                let d = (q - p) / len;
                if d.dot(sdir).abs() > ACROSS {
                    continue;
                }
                let (t, at) = crate::geom::project_on_segment(c.mid, p, q);
                if at.distance(c.mid) > 3.0 || self.rides_along_street(c, at, d) {
                    continue;
                }
                let s = arc[i - 1] + t * len;
                if hits.iter().any(|h| (h.0 - s).abs() < half) {
                    break;
                }
                // The end on the side the bike comes from first.
                let near_a = p.distance(a) <= p.distance(b);
                let pts = if f.joined[0] || f.joined[1] {
                    // Round the ring of decks as a walker goes, from this
                    // kerb to the other: never more than a short way round.
                    let (from, to) = if near_a { (c.a, c.b) } else { (c.b, c.a) };
                    let Some(nodes) = self.walk.route_nodes(from, to) else { break };
                    let pts: Vec<Vec2> = nodes.iter().map(|&n| self.walk.nodes[n as usize].pos).collect();
                    let walked: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
                    let raised = nodes.iter().any(|&n| self.walk.nodes[n as usize].level > 0.0);
                    if !raised || walked > half * 8.0 + RING_DETOUR {
                        break;
                    }
                    pts
                } else if near_a {
                    // [r5-stairs] Up and down every point of the stairs
                    // (a switchback's landing, a spiral's turns).
                    f.over_from(0)
                } else {
                    f.over_from(1)
                };
                // [r5-fixes] Harvey's flag 2 (Delacroix Boulevard): the
                // ride goes on along its own leg to abreast of the bridge's
                // first foot and steps across to it there, and back onto
                // the leg abreast of its last. Cut from the leg's far start
                // straight to the foot, a 235 m leg along the boulevard
                // became a diagonal 15-20 m out over the grass.
                let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else { break };
                let mut ride = Vec::with_capacity(pts.len() + 2);
                let on = abreast(first, p, q);
                if on.distance(first) > 1.0 && on.distance(p) > 1.0 {
                    ride.push(on);
                }
                ride.extend_from_slice(&pts);
                let off = abreast(last, p, q);
                if off.distance(last) > 1.0 && off.distance(q) > 1.0 {
                    ride.push(off);
                }
                hits.push((s, half, ride));
                break;
            }
        }
        if hits.is_empty() {
            return;
        }
        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut out: Vec<Vec2> = Vec::with_capacity(path.len() + hits.len() * 4);
        let mut h = 0;
        for (i, &v) in path.iter().enumerate() {
            // Bridges before this vertex (and the street under them) first.
            while h < hits.len() && hits[h].0 - hits[h].1 <= arc[i] {
                out.extend_from_slice(&hits[h].2);
                h += 1;
            }
            // A vertex out in the street a bridge spans is not ridden.
            if hits[..h].iter().any(|x| (arc[i] - x.0).abs() < x.1) && i + 1 < path.len() && i > 0 {
                continue;
            }
            out.push(v);
        }
        for x in &hits[h..] {
            out.extend_from_slice(&x.2);
        }
        *path = out;
    }

    /// Do vehicles coming in on `approach` of intersection `k` have the
    /// green to go straight or right (a left arrow alone is not a green for
    /// a bike going on)? Read from the connector lanes the signals set.
    pub(super) fn approach_green(&self, k: usize, approach: usize) -> bool {
        let Some(inter) = self.traffic.net.intersections.get(k) else { return true };
        if !inter.signalized || inter.phases.is_empty() {
            return true;
        }
        let mut any = false;
        for &(lane, ap) in &inter.connectors {
            if ap != approach {
                continue;
            }
            let l = &self.traffic.net.lanes[lane as usize];
            if l.turn >= 0 {
                any = true;
                if l.green {
                    return true;
                }
            }
        }
        // An approach with no straight or right movement: follow its
        // phase rather than wait forever.
        !any && inter.phases.get(inter.phase).is_some_and(|g| g.contains(&approach))
    }

    /// [r4-hunger] No light faces `approach` of intersection `k`: no lane
    /// comes into the junction on it (a one-way street out of it) and no
    /// phase serves it, so it is never green. A rider coming in that way
    /// (on the pavement, against the one-way) waited for that green for
    /// good: 2,200 cyclists stood at one such T on Harvey's day-62 city,
    /// starved and left.
    pub(super) fn approach_unlit(&self, k: usize, approach: usize) -> bool {
        let Some(inter) = self.traffic.net.intersections.get(k) else { return false };
        inter.signalized && !inter.phases.is_empty() && !inter.phases.iter().any(|g| g.contains(&approach)) && !inter.connectors.iter().any(|&(_, ap)| ap == approach)
    }

    /// Someone on foot on (or stepping onto) crossing `cr` last tick.
    ///
    /// [walk-networks] Only walkers: a rider gives way to people on a
    /// crossing, not to other bikes. Counting riders locked a roundabout in
    /// Harvey's city for days: bikes riding round the ring stood in the
    /// mouth of an arm (on its crosswalk, so they held it) giving way to
    /// bikes standing on the ring's crossing, who in turn gave way to them;
    /// hundreds piled up at three spots and the cars (sirens too) stopped
    /// for the bikes "in the road" for good.
    fn crossing_taken(&self, cr: u32, id: CitizenId) -> bool {
        let occ = &self.peds.occupants;
        let from = occ.partition_point(|x| x.0 < cr);
        occ[from..].iter().take_while(|x| x.0 == cr).any(|x| x.1 != id && self.citizens.get(x.1).is_some_and(|c| c.mode == TravelMode::Walk))
    }

    /// [r27-walkjam] Someone on foot out on crossing `cr` (stepped onto
    /// it, not waiting at its kerb) within `YIELD_REACH` of `at`, where a
    /// rider riding along the street meets it: in the rider's way.
    fn crossing_in_path(&self, cr: u32, id: CitizenId, at: Vec2) -> bool {
        let occ = &self.peds.occupants;
        let from = occ.partition_point(|x| x.0 < cr);
        occ[from..].iter().take_while(|x| x.0 == cr).any(|x| {
            x.1 != id
                && self.citizens.get(x.1).is_some_and(|c| c.mode == TravelMode::Walk && c.pos.distance(at) < YIELD_REACH)
                && self.peds.walkers.get(&x.1).is_some_and(|w| w.crossing.is_some_and(|(k, _)| k == cr))
        })
    }

    /// [r27-walkjam] A closed crossing with an open one over the same
    /// street within `TWIN_REACH`: the place is the open one's.
    fn closed_twin(&self, c: &crate::walk::Crossing) -> bool {
        c.closed
            && self.peds.cross_grid.in_box(c.mid - Vec2::splat(TWIN_REACH), c.mid + Vec2::splat(TWIN_REACH)).into_iter().any(|k| {
                self.walk.crossings.get(k as usize).is_some_and(|o| !o.closed && !o.shut && o.kind != CrossingKind::Jay && o.segment == c.segment && o.mid.distance(c.mid) < TWIN_REACH)
            })
    }

    /// Seconds before cross traffic reaches junction `node`: the nearest
    /// moving vehicle over the crosswalks of every arm but `arm`'s own.
    fn cross_traffic_gap(&self, node: Option<NodeId>, arm: SegmentId) -> f32 {
        let Some(node) = node else { return f32::INFINITY };
        let mut gap = f32::INFINITY;
        let at = self.roads.node(node).pos;
        for k in self.peds.cross_grid.in_box(at - Vec2::splat(40.0), at + Vec2::splat(40.0)) {
            let k = k as usize;
            let Some(c) = self.walk.crossings.get(k) else { continue };
            if c.node == Some(node) && c.segment != arm {
                if let Some(info) = self.peds.crossings.get(k) {
                    for &(l, s) in &info.lanes {
                        gap = gap.min(self.traffic.time_to_crossing(l, s, CROSSWALK_HALF * 2.0 + 0.6));
                    }
                }
            }
        }
        gap
    }

    /// How likely this rider is to run a light right now.
    fn rider_boldness(&self, id: CitizenId, r: &Rider, late: bool) -> f32 {
        let c = &self.citizens[id];
        jaywalk_chance(c.age, r.caution, r.hedonism, c.drunk, late)
    }

    /// The first crossing ahead of a rider at `pos` heading `dir` (within
    /// `reach`) that they must stop for, if any; crossings they ride over
    /// lawfully as a walker would are claimed in `feet` so drivers stop.
    ///
    /// [bridge-riders] Only the crossings of streets at the rider's own
    /// level (`leg`, the leg ridden, says how high that is): riding an
    /// elevated path or a viaduct over a street, its crossings are nothing
    /// to the rider, nor the rider anything to its drivers.
    #[allow(clippy::too_many_arguments)]
    ///
    /// `rest`: the ride on from here (the path from the leg's end), for
    /// the room past a junction (`room_past_junction`).
    fn rider_stop(&mut self, id: CitizenId, r: &mut Rider, pos: Vec2, dir: Vec2, reach: f32, late: bool, leg: (Vec2, Vec2), rest: &[Vec2], feet: &mut Feet) -> Option<Stop> {
        let tick = self.clock.tick;
        let seed = self.citizens[id].seed;
        let end = pos + dir * reach;
        // A crossing's box spans the street between its kerbs, so a ray that
        // meets it (riding along) or runs down it (riding across) comes
        // within a few metres of the box.
        let pad = Vec2::splat(3.5);
        let mut near = self.peds.cross_grid.in_box(pos.min(end) - pad, pos.max(end) + pad);
        if !near.is_empty() {
            if let Some(z) = self.leg_way_height(leg.0, leg.1, pos) {
                near.retain(|&cr| !self.crossing_apart_from(cr, z));
            }
        }
        // [r25-roadfix] (A1) On the walkers' way round a footbridge (a leg
        // of the walk graph, spliced into the ride by
        // `bike_over_footbridges`) the rider is one of the walkers: only the
        // crossing that leg is (an open one, a zebra the way round goes
        // over) is theirs. Harvey's Cinder Circus junction (day 108): the
        // way round its six footbridges runs along pavement edges that cut
        // over the 10 m of boulevard between two junctions; the riders on
        // them claimed the closed crossings under the decks, and the drivers
        // braked "for someone on a bike, crossing the road (no crosswalk)"
        // (the review counted 40 such stops in a sampled hour).
        if !near.is_empty() && self.leg_on_walk_graph(leg.0, leg.1) {
            let own = self.walk.crossing_between(leg.0, leg.1).filter(|&cr| self.walk.crossings.get(cr as usize).is_some_and(|c| !c.closed));
            near.retain(|&cr| Some(cr) == own);
        }
        // [review] Per junction, the crosswalk best aligned with the ride
        // is the one over the arm the rider comes in on: only its light
        // is theirs. At a five-arm junction a neighbouring arm's crosswalk
        // can lie within 45 degrees of the ride too; obeying both lights
        // (never green together) held every rider there for good.
        let mut own_arm: Vec<(NodeId, f32)> = Vec::new();
        for &cr in &near {
            let Some(crossing) = self.walk.crossings.get(cr as usize) else { continue };
            let Some(n) = crossing.node else { continue };
            if crossing.kind == CrossingKind::Jay || self.roads.segments.len() <= crossing.segment.0 as usize {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(crossing.segment);
            let along = dir.dot((s1 - s0).normalize_or_zero()).abs();
            let (a, b) = (self.walk.nodes[crossing.a as usize].pos, self.walk.nodes[crossing.b as usize].pos);
            if along < ALONG || ray_hits(pos, dir, reach, a, b).is_none() {
                continue;
            }
            match own_arm.iter_mut().find(|(m, _)| *m == n) {
                Some(e) => e.1 = e.1.max(along),
                None => own_arm.push((n, along)),
            }
        }
        let inside = self.in_junction_box(pos);
        let mut best: Option<Stop> = None;
        for cr in near {
            let Some(crossing) = self.walk.crossings.get(cr as usize) else { continue };
            if crossing.kind == CrossingKind::Jay || self.roads.segments.len() <= crossing.segment.0 as usize {
                continue;
            }
            let (s0, s1) = self.roads.segment_points(crossing.segment);
            let sdir = (s1 - s0).normalize_or_zero();
            let along = dir.dot(sdir).abs();
            let (a, b) = (self.walk.nodes[crossing.a as usize].pos, self.walk.nodes[crossing.b as usize].pos);
            let signal = self.peds.crossings.get(cr as usize).and_then(|i| i.signal);
            let stop = if along >= ALONG {
                // Riding along the street over this crosswalk.
                let Some(t) = ray_hits(pos, dir, reach, a, b) else { continue };
                let near_edge = t - CROSSWALK_HALF;
                if near_edge < -0.2 {
                    // Already on it: ride on.
                    continue;
                }
                let at = (near_edge - STOP_SHORT).max(0.0);
                // Into the junction, with lights: the approach's signal.
                let entering = crossing.node.is_some_and(|n| (self.roads.node(n).pos - crossing.mid).dot(dir) > 0.0);
                let own = crossing.node.is_none_or(|n| own_arm.iter().any(|(m, best)| *m == n && along >= *best));
                // [r27-crossings] Once inside a junction, no light stops
                // the rider: it clears the junction (flag 19).
                let entering = entering && own && !inside;
                // [r4-hunger] In on an arm no light faces: no green comes,
                // so in a gap in the cross traffic, as where there are no
                // lights.
                let unlit = entering && signal.is_some_and(|(k, ap)| self.approach_unlit(k as usize, ap as usize));
                let red = match signal {
                    Some((k, ap)) if entering && !unlit && !self.approach_green(k as usize, ap as usize) => Some((k, ap)),
                    _ => None,
                };
                // [r27-crossings] The bike box: at a signalled junction's
                // stop line, columns across the approach's car lanes.
                let box_cols = if entering && signal.is_some() && !unlit { self.bike_box_columns(crossing.segment, dir) } else { 0 };
                if unlit && self.cross_traffic_gap(crossing.node, crossing.segment) < gap_needed(r.caution, late) {
                    Some(Stop { at, cr, side: 0.0, box_cols: 0 })
                } else if let Some((k, ap)) = red {
                    // Call the bike's phase: a detector would see it.
                    if let Some(inter) = self.traffic.net.intersections.get(k as usize) {
                        if let Some(g) = inter.phases.get(inter.phase).filter(|g| !g.contains(&(ap as usize))) {
                            if let Some(&other) = g.first() {
                                if let Some(x) = feet.calls.get_mut(k as usize).and_then(|v| v.get_mut(other)) {
                                    *x = true;
                                }
                            }
                        }
                    }
                    let since = match r.waiting {
                        Some((c, t)) if c == cr => t,
                        _ => tick,
                    };
                    // [r27-crossings] At most a rare offence, never into
                    // moving traffic (`RED_RUN_SHARE`, `RED_RUN_CLEAR_S`).
                    let p = self.rider_boldness(id, r, late) * RED_RUN_SHARE;
                    let bold = p > 0.0 && hash01(seed, since + (tick - since) / RED_ROLL_TICKS, cr as u64 ^ RED_SALT) < p;
                    let gap = self.cross_traffic_gap(crossing.node, crossing.segment);
                    if bold && gap >= RED_RUN_CLEAR_S && !self.crossing_taken(cr, id) {
                        if r.ran != Some(cr) {
                            r.ran = Some(cr);
                            self.peds.red_lights_run_today += 1;
                            self.peds.red_lights_run_total += 1;
                        }
                        continue;
                    }
                    if r.waiting.is_none_or(|(c, _)| c != cr) {
                        r.waiting = Some((cr, tick));
                    }
                    Some(Stop { at, cr, side: 0.0, box_cols })
                } else if self.crossing_in_path(cr, id, pos + dir * t) {
                    // Somebody is on the zebra: give way. [r4-hunger] Not
                    // for good: a zebra in front of a busy grocer never
                    // emptied and a hundred riders stood at it all day, so
                    // after a few minutes the rider wheels through among
                    // the walkers. [r27-walkjam] Only to walkers out on it
                    // in the rider's own way (`crossing_in_path`).
                    let since = match r.waiting {
                        Some((c, t)) if c == cr => t,
                        _ => {
                            r.waiting = Some((cr, tick));
                            tick
                        }
                    };
                    // [r27-crossings] Inside a junction too: a rider turning
                    // out of it gives way to walkers crossing on their walk
                    // light, as a turning driver does (it rode through them
                    // after one tick before).
                    (tick.saturating_sub(since) < RIDER_YIELD_PATIENCE_TICKS).then_some(Stop { at, cr, side: 0.0, box_cols: 0 })
                } else if entering && crossing.node.is_some_and(|n| !self.room_past_junction(id, r, n, pos, t + CROSSWALK_HALF, rest, feet)) {
                    // [r27-crossings] Don't block the box: no room past the
                    // junction for this rider, so it waits at the stop line
                    // (a queue from the next junction reached back to this
                    // one, and the riders who rode in stood inside it: flag
                    // 19). Not for good (`BOX_PATIENCE_TICKS`).
                    let since = match r.waiting {
                        Some((c, t)) if c == cr => t,
                        _ => {
                            r.waiting = Some((cr, tick));
                            tick
                        }
                    };
                    (tick.saturating_sub(since) < BOX_PATIENCE_TICKS).then_some(Stop { at, cr, side: 0.0, box_cols })
                } else {
                    None
                }
            } else if along <= ACROSS {
                // Straight over the street on a footpath's line: as a walker.
                // [r27-walkjam] Not over a closed crosswalk beside an open
                // one: on Harvey's DC2 (-5,624) the riders on the open one
                // held the drivers, and those behind stood in the road
                // before the closed one 2 m on, waiting for the drivers they
                // held to go: 140 bikes and the street stood for hours.
                if self.closed_twin(crossing) {
                    continue;
                }
                let to_mid = crossing.mid - pos;
                let t_mid = to_mid.dot(dir);
                if to_mid.perp_dot(dir).abs() > 3.0 || t_mid < -12.0 || t_mid > reach + 12.0 || self.rides_along_street(crossing, pos + dir * t_mid, dir) {
                    continue;
                }
                let hw = self.roads.segment(crossing.segment).half_width();
                let entry = t_mid - hw;
                if entry > reach || t_mid + hw < 0.0 {
                    continue;
                }
                if entry <= 0.3 {
                    // On the street now: drivers see a rider on the zebra.
                    feet.occupied.push((cr, id));
                    continue;
                }
                // [r27-crossings] The one foot-crossing rule, as for walkers
                // (`World::foot_crossing`): the walk light (never against
                // it), a push button, a lawful gap at a zebra, time to get
                // over an unmarked crossing, lights and sirens.
                let since = match r.waiting {
                    Some((c, t)) if c == cr => t,
                    _ => tick,
                };
                let speed_mps = self.config.bike_speed / self.config.traffic_seconds_per_tick.max(0.1);
                let who = Crosser { caution: r.caution, late, gap_seen: 1.0, speed_mps };
                // [r27-crossings] Stood in a queue for it already: that
                // counts as waiting here too (`Rider::stood_since`).
                let since = if r.stood_since > 0 { since.min(r.stood_since) } else { since };
                let go = self.foot_crossing(cr, &who, since) != Decision::Wait;
                if let Some((k, ap)) = signal {
                    if let Some(x) = feet.calls.get_mut(k as usize).and_then(|v| v.get_mut(ap as usize)) {
                        *x = true;
                    }
                } else if crossing.button && !go {
                    feet.presses.push(cr);
                }
                if go {
                    if entry < reach {
                        feet.occupied.push((cr, id));
                    }
                    None
                } else {
                    if r.waiting.is_none_or(|(c, _)| c != cr) {
                        r.waiting = Some((cr, tick));
                    }
                    Some(Stop { at: (entry - 0.5).max(0.0), cr, side: 0.0, box_cols: 0 })
                }
            } else {
                None
            };
            if let Some(s) = stop {
                if best.as_ref().is_none_or(|b| s.at < b.at) {
                    best = Some(s);
                }
            }
        }
        // [r27-crossings] A two-stage left turn: wait in the turn box for
        // the way out's green (the only light that stops a rider inside a
        // junction, out of the way of the riders going straight on).
        if let (Some(&v), Some(&next)) = (rest.first(), rest.get(1)) {
            let to_v = (v - pos).dot(dir);
            if (-0.1..=reach + 0.1).contains(&to_v) {
                if let Some((cr, _, _)) = self.turn_box(leg.0, v, next).filter(|&(_, k, ap)| !self.approach_green(k, ap)) {
                    let since = match r.waiting {
                        Some((c, t)) if c == cr => t,
                        _ => {
                            r.waiting = Some((cr, tick));
                            tick
                        }
                    };
                    // Not for good: a light that never comes round (a
                    // phase skipped for want of calls) lets it go on.
                    let at = (to_v - 0.05).max(0.0);
                    if tick.saturating_sub(since) < TURN_BOX_PATIENCE_TICKS && best.as_ref().is_none_or(|b| at < b.at) {
                        best = Some(Stop { at, cr, side: 0.0, box_cols: 0 });
                    }
                }
            }
        }
        // [r27-crossings] Waiting riders queue a bike's length apart, not
        // on one spot (flag 19: "drawn on top of each other").
        best.map(|s| {
            let (at, side) = self.queue_spot(id, pos, dir, s.at, s.box_cols, feet);
            Stop { at, cr: s.cr, side, box_cols: s.box_cols }
        })
    }

    /// [r27-crossings] Columns of bike box at the stop line of `seg` for a
    /// rider riding `dir` along it: one per car lane its way (at most
    /// `BIKE_BOX_COLUMNS`); none against a one-way or on a footpath.
    fn bike_box_columns(&self, seg: SegmentId, dir: Vec2) -> u8 {
        let Some(s) = self.roads.try_segment(seg) else { return 0 };
        if s.kind != crate::roads::RoadKind::Street {
            return 0;
        }
        let (s0, s1) = self.roads.segment_points(seg);
        let lanes = if dir.dot(s1 - s0) >= 0.0 { s.lanes_fwd } else { s.lanes_bwd };
        lanes.min(BIKE_BOX_COLUMNS)
    }

    /// [r27-crossings] Don't block the box: is there room for this rider
    /// past the junction it is about to enter (the crosswalk it meets
    /// `enter_m` metres on is its way in)? Room is the far side's crosswalk
    /// and a bike's length beyond it with no rider standing there in the
    /// rider's place abreast; with only the other place free, the rider
    /// filters into that one (`Rider::lane`). Read along the ride itself
    /// (`rest`), so a turn looks down the street it turns into.
    #[allow(clippy::too_many_arguments)]
    fn room_past_junction(&self, id: CitizenId, r: &mut Rider, node: NodeId, pos: Vec2, enter_m: f32, rest: &[Vec2], feet: &mut Feet) -> bool {
        if rest.is_empty() || feet.bikes.is_empty() {
            return true;
        }
        let Some((centre, radius)) = self.junction_box(node) else { return true };
        let in_box = |p: Vec2| p.distance(centre) < radius - 0.3;
        // The ride ahead as points a metre apart, from the far edge of the
        // crosswalk in, up to `BOX_LOOK_M`.
        let mut pts: Vec<Vec2> = Vec::new();
        let mut from = pos;
        let mut along = 0.0f32;
        let mut next = enter_m;
        for &to in rest {
            let len = from.distance(to);
            while next <= along + len && next <= BOX_LOOK_M {
                pts.push(from + (to - from) * ((next - along) / len.max(1e-3)));
                next += 1.0;
            }
            along += len;
            from = to;
            if next > BOX_LOOK_M {
                break;
            }
        }
        // A two-stage left turn here: room is a free place in the turn box.
        let my_slot = self.rider_slot(id);
        let mut prev = pos;
        for w in rest.windows(2) {
            if w[0].distance(centre) >= radius {
                if prev.distance(centre) < radius {
                    break;
                }
                prev = w[0];
                continue;
            }
            if self.turn_box(prev, w[0], w[1]).is_some() {
                let mut spots = [1u16; 2];
                let (cx, cy) = super::pedestrians::bike_cell(w[0]);
                for x in cx - 1..=cx + 1 {
                    for y in cy - 1..=cy + 1 {
                        for snap in feet.bikes.get(&(x, y)).into_iter().flatten() {
                            if snap.id != id && snap.level.abs() <= ON_WALKWAY && snap.moved.length() <= 0.05 && snap.pos.distance(w[0]) < FOLLOW_GAP {
                                spots[self.rider_slot(snap.id) as usize] = 0;
                            }
                        }
                    }
                }
                return Self::claim_room(feet, node, w[0] - centre, spots, r, my_slot);
            }
            prev = w[0];
        }
        // In, then out: the stretch past the junction box, as far as
        // `LANDING_LOOK_M`.
        let Some(first_in) = pts.iter().position(|&p| in_box(p)) else { return true };
        let Some(out) = pts[first_in..].iter().position(|&p| !in_box(p)).map(|k| k + first_in) else { return true };
        let stretch = &pts[out..(out + LANDING_LOOK_M as usize).min(pts.len())];
        if stretch.is_empty() {
            return true;
        }
        // How far along it each place abreast is clear of riders standing
        // there (a queue reaching back), metres; and the riders still
        // moving in it, short of that, who will stand at its tail.
        let mut free = [f32::INFINITY; 2];
        let mut moving: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        let (lo, hi) = stretch.iter().fold((stretch[0], stretch[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let ((x0, y0), (x1, y1)) = (super::pedestrians::bike_cell(lo), super::pedestrians::bike_cell(hi));
        for x in x0..=x1 {
            for y in y0..=y1 {
                let Some(ids) = feet.bikes.get(&(x, y)) else { continue };
                for snap in ids {
                    if snap.id == id || snap.level.abs() > ON_WALKWAY {
                        continue;
                    }
                    if let Some(k) = stretch.iter().position(|z| z.distance(snap.pos) <= FOLLOW_LANE + 0.3) {
                        let s = self.rider_slot(snap.id) as usize;
                        if snap.moved.length() > 0.05 {
                            moving[s].push(k as f32);
                        } else {
                            free[s] = free[s].min(k as f32);
                        }
                    }
                }
            }
        }
        // Room to stand clear past the far crosswalk, a bike's length
        // behind the last one standing: so many riders may go in now.
        let need = 2.0 * CROSSWALK_HALF + FOLLOW_GAP;
        let spots: [u16; 2] = std::array::from_fn(|s| {
            let f = free[s];
            if f.is_infinite() {
                return u16::MAX;
            }
            let ahead = moving[s].iter().filter(|&&k| k < f).count() as u16;
            if f >= need { (1 + ((f - need) / FOLLOW_GAP) as u16).saturating_sub(ahead) } else { 0 }
        });
        Self::claim_room(feet, node, stretch[0] - centre, spots, r, my_slot)
    }

    /// [r27-crossings] Take one of `spots` places (by place abreast) past
    /// junction `node` on the way out lying `out` from its middle, counting
    /// the riders who took one earlier this tick (`Feet::box_claims`: they
    /// all saw the same riders standing at the start of the tick, and a
    /// column of them rode in together and stood inside). The rider's own
    /// place abreast first, else the other one, which it filters into
    /// (`Rider::lane`).
    fn claim_room(feet: &mut Feet, node: NodeId, out: Vec2, spots: [u16; 2], r: &mut Rider, my_slot: u8) -> bool {
        let bearing = ((out.y.atan2(out.x) / std::f32::consts::TAU * 16.0).round() as i32).rem_euclid(16) as u8;
        for slot in [my_slot, my_slot ^ 1] {
            let taken = feet.box_claims.entry((node.0, bearing, slot)).or_insert(0);
            if *taken < spots[slot as usize] {
                *taken += 1;
                if slot != my_slot {
                    r.lane ^= 1;
                }
                return true;
            }
        }
        false
    }

    /// [r27-crossings] Where a rider at `pos` heading `dir` stops for a stop
    /// `at` metres on: `FOLLOW_GAP` behind the last rider in its place
    /// abreast already standing at or just short of that point.
    ///
    /// [r27-crossings] With a bike box (`box_cols` columns), a rider still
    /// coming up to the stop takes the front-most free place in it instead
    /// when that is further on: (metres on, metres toward the road's middle).
    fn queue_spot(&self, id: CitizenId, pos: Vec2, dir: Vec2, at: f32, box_cols: u8, feet: &Feet) -> (f32, f32) {
        let line = self.line_spot(id, pos, dir, at, feet);
        if box_cols == 0 || at < 0.5 || line >= at - 0.05 {
            return (line, 0.0);
        }
        let slot = self.rider_slot(id);
        let centre = Vec2::new(dir.y, -dir.x);
        let stop = pos + dir * at;
        let r = 1;
        let (cx, cy) = super::pedestrians::bike_cell(stop);
        let mut standing: Vec<Vec2> = Vec::new();
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                let Some(ids) = feet.bikes.get(&(x, y)) else { continue };
                for snap in ids {
                    if snap.id != id && snap.level.abs() <= ON_WALKWAY && snap.moved.length() <= 0.05 && self.rider_slot(snap.id) == slot {
                        standing.push(snap.pos);
                    }
                }
            }
        }
        for row in 0..BIKE_BOX_ROWS {
            let ahead = at - row as f32 * FOLLOW_GAP;
            if ahead <= line + 0.05 {
                break;
            }
            for col in 1..=box_cols {
                let side = col as f32 * BIKE_BOX_COLUMN_M;
                let spot = stop - dir * (row as f32 * FOLLOW_GAP) + centre * side;
                if standing.iter().all(|p| p.distance(spot) > FOLLOW_GAP * 0.8) {
                    return (ahead, side);
                }
            }
        }
        (line, 0.0)
    }

    /// The place in the queue on the bike line itself (`queue_spot`).
    fn line_spot(&self, id: CitizenId, pos: Vec2, dir: Vec2, at: f32, feet: &Feet) -> f32 {
        let slot = self.rider_slot(id);
        let mut spot = at;
        let r = ((at + FOLLOW_GAP) / super::pedestrians::BIKE_CELL).ceil() as i32;
        let (cx, cy) = super::pedestrians::bike_cell(pos);
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                let Some(ids) = feet.bikes.get(&(x, y)) else { continue };
                for snap in ids {
                    if snap.id == id || snap.place != 1 || snap.level.abs() > ON_WALKWAY || self.rider_slot(snap.id) != slot {
                        continue;
                    }
                    let rel = snap.pos - pos;
                    let along = rel.dot(dir);
                    if along > 0.05 && along <= at + 0.5 && rel.perp_dot(dir).abs() <= FOLLOW_LANE {
                        spot = spot.min(along - FOLLOW_GAP);
                    }
                }
            }
        }
        spot.max(0.0)
    }

    /// [r27-crossings] Does a ride from `prev` over junction `n` to `next`,
    /// heading `d` in and `e` out, turn there in two stages? A turn across
    /// the traffic (away from the kerb, more than 60 degrees) at a junction
    /// with signals where either street is a big one (`TWO_STAGE_LANES`).
    pub(in crate::world) fn two_stage_left(&self, n: NodeId, prev: NodeId, next: NodeId, d: Vec2, e: Vec2) -> bool {
        if d.dot(e) > 0.5 || e.dot(Vec2::new(-d.y, d.x)) > -0.5 {
            return false;
        }
        let lanes = |a: NodeId| self.roads.neighbors(n).find(|(o, _)| *o == a).map_or(0, |(_, sid)| self.roads.segment(sid).lanes_fwd + self.roads.segment(sid).lanes_bwd);
        if lanes(prev).max(lanes(next)) < TWO_STAGE_LANES {
            return false;
        }
        self.junction_signal_towards(n, -e).is_some_and(|(_, k, ap)| !self.approach_unlit(k, ap))
    }

    /// [r27-crossings] The signalled crosswalk over the arm of junction `n`
    /// lying `toward` from its middle, and its light (crossing,
    /// intersection, approach).
    fn junction_signal_towards(&self, n: NodeId, toward: Vec2) -> Option<(u32, usize, usize)> {
        if self.roads.nodes.len() <= n.0 as usize {
            return None;
        }
        let at = self.roads.node(n).pos;
        let reach = Vec2::splat(30.0);
        let mut best: Option<(f32, u32, usize, usize)> = None;
        for k in self.peds.cross_grid.in_box(at - reach, at + reach) {
            let Some(c) = self.walk.crossings.get(k as usize).filter(|c| c.node == Some(n) && c.kind == CrossingKind::Junction && !c.closed) else { continue };
            let Some((i, ap)) = self.peds.crossings.get(k as usize).and_then(|x| x.signal) else { continue };
            let along = (c.mid - at).normalize_or_zero().dot(toward);
            if along > 0.7 && best.is_none_or(|b| along > b.0) {
                best = Some((along, k, i as usize, ap as usize));
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }

    /// [r27-crossings] A two-stage left turn's turn box at path point `v`
    /// (ridden in from `from`, on to `next`): the crosswalk whose light the
    /// riders there wait for (the way out's traffic comes over it) and that
    /// light. Recognised from the path's shape alone (a sharp turn across
    /// the traffic inside a signalled junction: `route_path` rounds every
    /// other turn), so old rides and saves need nothing.
    fn turn_box(&self, from: Vec2, v: Vec2, next: Vec2) -> Option<(u32, usize, usize)> {
        let (d, e) = ((v - from).normalize_or_zero(), (next - v).normalize_or_zero());
        if d.dot(e) > 0.5 || e.dot(Vec2::new(-d.y, d.x)) > -0.5 {
            return None;
        }
        let reach = Vec2::splat(30.0);
        let n = self
            .peds
            .cross_grid
            .in_box(v - reach, v + reach)
            .into_iter()
            .filter_map(|k| self.walk.crossings.get(k as usize))
            .filter(|c| c.kind == CrossingKind::Junction && !c.closed)
            .filter_map(|c| c.node)
            .find(|&n| self.junction_box(n).is_some_and(|(at, r)| v.distance(at) < r + TURN_BOX_REACH_M))?;
        // A way out no light ever serves (a one-way street out of the
        // junction): no turn box, or its riders would wait there for good.
        self.junction_signal_towards(n, -e).filter(|&(_, k, ap)| !self.approach_unlit(k, ap))
    }

    /// [r27-crossings] A junction's box: its middle and how far out its
    /// nearest crosswalk's inner edge is (None: no crosswalks).
    fn junction_box(&self, n: NodeId) -> Option<(Vec2, f32)> {
        if self.roads.nodes.len() <= n.0 as usize {
            return None;
        }
        let at = self.roads.node(n).pos;
        let reach = Vec2::splat(30.0);
        self.peds
            .cross_grid
            .in_box(at - reach, at + reach)
            .into_iter()
            .filter_map(|k| self.walk.crossings.get(k as usize))
            .filter(|c| c.node == Some(n) && c.kind == CrossingKind::Junction && !c.closed)
            .map(|c| c.mid.distance(at) - CROSSWALK_HALF)
            .reduce(f32::min)
            .map(|r| (at, r))
    }

    /// [r27-crossings] Is `pos` inside a junction: nearer its middle than
    /// any of its crosswalks (past every approach's stop line)?
    fn in_junction_box(&self, pos: Vec2) -> bool {
        let reach = Vec2::splat(30.0);
        let mut radius: Vec<(NodeId, Vec2, f32)> = Vec::new();
        for k in self.peds.cross_grid.in_box(pos - reach, pos + reach) {
            let Some(c) = self.walk.crossings.get(k as usize) else { continue };
            let Some(n) = c.node.filter(|_| c.kind == CrossingKind::Junction && !c.closed) else { continue };
            if self.roads.nodes.len() <= n.0 as usize {
                continue;
            }
            let at = self.roads.node(n).pos;
            let r = c.mid.distance(at) - CROSSWALK_HALF;
            match radius.iter_mut().find(|x| x.0 == n) {
                Some(x) => x.2 = x.2.min(r),
                None => radius.push((n, at, r)),
            }
        }
        radius.iter().any(|&(_, at, r)| pos.distance(at) < r - 0.3)
    }

    /// One tick of riding for `id` (by bike, `Activity::Traveling`): true
    /// once the path is done.
    /// [r14-photofix] How far a rider at `pos` riding towards `target` may
    /// go this tick (at most `budget`) and stay `FOLLOW_GAP` behind the
    /// rider ahead of them: one within `FOLLOW_LANE` of their line, heading
    /// the same way. Every bike rides the same shoulder line at the same
    /// speed, so riders who set off together (a household, a shop trip) or
    /// met at a red light rode on inside each other: the photographer found
    /// two and three riders on one exact point (photo report 2026-11-22,
    /// finding 2). Now they queue at a stop line a bike's length apart and
    /// leave it one after another.
    ///
    /// [r18-bikes] Only riders on the street (`ON_WALKWAY`):
    /// Harvey's flag 4, a rider on the street under a footbridge waited
    /// for one wheeling a bike up its stairs and over its deck, 6 m above,
    /// whose own line ran the same way, and those on the stairs for the
    /// ones under them: a queue of 170 riders stood behind them, moving
    /// only when the patience ran out.
    ///
    /// [r18-bikes] Also the place in a queue at a stop the binding rider
    /// ahead has (`Feet::bikes`; 0: it is not in one).
    pub(super) fn room_ahead(&self, id: CitizenId, pos: Vec2, target: Vec2, budget: f32, feet: &Feet) -> (f32, u16, Option<CitizenId>) {
        let d = pos.distance(target);
        if d < 1e-3 || feet.bikes.is_empty() {
            return (budget, 0, None);
        }
        let my_level = self.citizens.get(id).map_or(0.0, |c| self.rider_level(c));
        let my_seed = self.citizens.get(id).map_or(0, |c| c.seed);
        let my_slot = self.rider_slot(id);
        // Wheeling the bike up a footbridge's stairs or over its deck (or
        // through a walk tunnel) the rider is one of the walkers there,
        // who keep no following gap: queued one behind another up a
        // stairway, a rider stopped by another stopped by the first
        // stood there for good (a ring of decks over a slip road held a
        // hundred riders all morning).
        if my_level.abs() > ON_WALKWAY {
            return (budget, 0, None);
        }
        let dir = (target - pos) / d;
        let reach = budget + FOLLOW_GAP;
        let r = (reach / super::pedestrians::BIKE_CELL).ceil() as i32;
        let (cx, cy) = super::pedestrians::bike_cell(pos);
        let mut room = budget;
        let mut queue = 0u16;
        let mut by = None;
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                let Some(ids) = feet.bikes.get(&(x, y)) else { continue };
                for snap in ids {
                    let (o, level, place) = (snap.id, snap.level, snap.place);
                    if o == id || level.abs() > ON_WALKWAY {
                        continue;
                    }
                    let Some(c) = self.citizens.get(o) else { continue };
                    if c.mode != TravelMode::Bike || !c.activity.is_traveling() {
                        continue;
                    }
                    // [r18-motion] Beside, not ahead: the other place abreast.
                    if self.rider_slot(o) != my_slot {
                        continue;
                    }
                    // [r18-motion] Where the rider ahead will be: where it is
                    // now if it has ridden this tick already (`Feet::ridden`),
                    // else where it
                    // stood at the start plus the way it rode last tick
                    // (along this rider's line). Measured from where it
                    // stood, a column of riders a gap apart moved only
                    // where the one in front happened to ride first: the
                    // rest stood, "held", until the patience ran out, and
                    // then all rode through each other for three ticks
                    // (Harvey's bike jams, 2026-11-26: 80 of 100 riders on
                    // one path standing at a time, in pulses).
                    let ridden = feet.ridden.contains(&o);
                    let rel = if ridden { c.pos - pos } else { snap.pos - pos };
                    let ahead = if ridden { 0.0 } else { snap.moved.dot(dir).clamp(0.0, budget) };
                    let along = rel.dot(dir) + ahead;
                    if rel.dot(dir) > reach || rel.dot(dir) < -0.01 || rel.perp_dot(dir).abs() > FOLLOW_LANE {
                        continue;
                    }
                    // Two already all but inside each other (met at an
                    // angle, or on one point): the lower id goes first, so
                    // two can never hold each other up for good.
                    if rel.dot(dir) < NEAR && o > id {
                        continue;
                    }
                    let (hs, hc) = c.heading.sin_cos();
                    if Vec2::new(hc, hs).dot(dir) < 0.6 {
                        continue;
                    }
                    // [r18-bikes] On one point with a rider not waiting at
                    // a stop (a stack at a stop line, leaving on the
                    // green): each moves off at its own share of the pace,
                    // so the stack strings out into a line in a tick or two.
                    // Held a bike's length back each, a stack of thirty at
                    // a light left it one a tick and never cleared.
                    let here = if rel.dot(dir) < NEAR && place != 1 { budget * (0.25 + 0.6 * crate::hash::hash01(my_seed, 0, 0x57AC)) } else { (along - FOLLOW_GAP).max(0.0) };
                    if here < room {
                        room = here;
                        queue = place;
                        by = Some(o);
                    }
                }
            }
        }
        (room, queue, by)
    }

    /// [r18-bikes] The height a rider is at for the following gap: up a
    /// footbridge's stairs or on its deck (above 0), down a walk tunnel
    /// (below 0), else 0. Read from the walk nodes of the leg ridden, so
    /// cheap enough for every rider every tick.
    pub(super) fn rider_level(&self, c: &Citizen) -> f32 {
        match &c.activity {
            Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => self.walk.level_on_leg(path[*idx - 1], path[*idx], c.pos),
            _ => 0.0,
        }
    }

    pub(super) fn step_rider(&mut self, id: CitizenId, feet: &mut Feet) -> bool {
        crate::prof_scope!("step_rider");
        let speed = self.config.bike_speed;
        let seed = {
            let c = &mut self.citizens[id];
            c.prev_pos = c.pos;
            c.prev_heading = c.heading;
            c.seed
        };
        let late = match &self.citizens[id].activity {
            Activity::Traveling { purpose, .. } => self.late_for_work(id, *purpose),
            _ => false,
        };
        let mut act = std::mem::replace(&mut self.citizens[id].activity, Activity::Idle);
        let Activity::Traveling { path, idx, .. } = &mut act else {
            self.citizens[id].activity = act;
            return false;
        };
        let mut r = self.peds.riders.get(&id).copied().unwrap_or_else(|| {
            let (caution, hedonism) = driver_traits(seed);
            Rider { waiting: None, ran: None, caution, hedonism, bridges: 0, held: 0, queue: 0, lane: 0, stood_since: 0 }
        });
        let mut pos = self.citizens[id].pos;
        let mut heading = self.citizens[id].heading;
        let mut budget = speed;
        let mut stopped: Option<u32> = None;
        let mut rail_wait: Option<usize> = None;
        let mut guard = 0;
        // [walk-crossings] Up a footbridge's stairs and over its deck the
        // bike is wheeled, at a walk.
        let mut wheeled = false;
        // [r1-roads] (section C) A footbridge put up (or a ring of decks
        // joined) since the ride was planned: the rest of it goes over, as
        // a walker re-plans (riders used to cross at grade under bridges
        // built after they set off).
        let walk_key = self.walk.version + 1;
        if r.bridges != walk_key {
            r.bridges = walk_key;
            if !self.walk.footbridges.is_empty() && *idx < path.len() {
                // [r25-roadfix] (A1) Part way along a leg of the walkers'
                // way (over or round a bridge already), the rest is fitted
                // from that leg's start, a walk node, so the leg is known
                // for one (`leg_on_walk_graph`) and not spliced over again.
                let start = if *idx > 0 && self.leg_on_walk_graph(path[*idx - 1], path[*idx]) { path[*idx - 1] } else { pos };
                let mut rest: Vec<Vec2> = std::iter::once(start).chain(path[*idx..].iter().copied()).collect();
                let n = rest.len();
                crate::prof!("rider_footbridges", self.bike_over_footbridges(&mut rest));
                if rest.len() != n {
                    path.truncate(*idx);
                    path.extend_from_slice(&rest[1..]);
                }
            }
        }
        // [r14-photofix] The following gap: no closer than `FOLLOW_GAP`
        // behind the rider ahead on the same line.
        // Held up past `GAP_PATIENCE` (a rider ahead stopped for good: one
        // waiting at a light that never serves it, a broken-down queue), the
        // rider goes round for `PASS_TICKS`, as cyclists do: with the gap
        // kept for good, a town's riders queued behind such a one and
        // starved.
        // [r18-bikes] Behind a queue at a stop (a red light, a zebra:
        // `Rider::queue`) the rider waits its turn (`QUEUE_PATIENCE`, two
        // minutes); held up by a rider stopped for no such reason it goes
        // round much sooner (`GAP_PATIENCE`). Every held rider counted toward going
        // round, and every one that went round stacked onto the stop line
        // (one point, one rider leaving it a tick), while a rider stopped
        // anywhere held all behind it 25 ticks: over a day 61% of
        // Harvey's riders stood at any moment, 95% of them behind another
        // bike, and a bike trip took 145 minutes.
        let patience = if r.queue > 0 { QUEUE_PATIENCE } else { GAP_PATIENCE };
        let queue_before = r.queue;
        r.queue = 0;
        if *idx < path.len() {
            if r.held >= patience {
                // [r18-motion] Round it: into the other place abreast, for good.
                if r.held == patience {
                    r.lane ^= 1;
                }
                r.held = if r.held >= patience + PASS_TICKS { 0 } else { r.held + 1 };
            } else {
                let (room, place, by) = self.room_ahead(id, pos, path[*idx], budget, feet);
                // [r18-motion] Kept back by a rider that has not ridden yet
                // this tick: ride after it (`Feet::deferred`), so a column
                // moves off together, each a gap behind where the one ahead
                // got to. One tick a rider, a column of fifty took fifty
                // ticks to get going; those still standing ran out of
                // patience and rode through the rest for three ticks, and
                // the column stood and surged in pulses (the motion probe at
                // Harvey's flag of 2026-11-26).
                if feet.may_defer && room < budget - 1e-3 {
                    if let Some(o) = by.filter(|o| !feet.ridden.contains(o) && self.citizens.get(*o).is_some_and(|c| c.mode == TravelMode::Bike && c.activity.is_traveling())) {
                        feet.deferred.push((id, o));
                        self.citizens[id].activity = act;
                        // Kept as it was (with the ride fitted to the
                        // footbridges, `bridges`) for the ride later on.
                        r.queue = queue_before;
                        self.peds.riders.insert(id, r);
                        return false;
                    }
                }
                let blocked = room < budget * 0.5;
                if let Some(o) = by.filter(|_| blocked) {
                    self.peds.held_by.insert(id, o);
                }
                if blocked && place > 0 && place < MAX_QUEUE {
                    r.queue = place;
                }
                r.held = if blocked { r.held + 1 } else { 0 };
                budget = room;
            }
        }
        // Crossings matter only once the walk graph and lanes are matched.
        let rules = !self.peds.cross_grid.is_empty() && self.peds.crossings.len() == self.walk.crossings.len();
        while budget > 1e-4 && *idx < path.len() && guard < 64 {
            guard += 1;
            let target = path[*idx];
            let d = pos.distance(target);
            let from = if *idx > 0 { path[*idx - 1] } else { pos };
            if !wheeled && !self.walk.raised.is_empty() && (self.walk.level_at_node(from) > 0.0 || self.walk.level_at_node(target) > 0.0) {
                wheeled = true;
                budget *= self.config.walk_speed / speed.max(1e-3);
            }
            if d > 1e-3 {
                let dir = (target - pos) / d;
                heading = dir.y.atan2(dir.x);
                // [walk-networks] Down in a tunnel the crossings and level
                // crossings of the ways above are nothing to the rider (a
                // bike under a roundabout gave way to its crossings and,
                // standing there, held its traffic up).
                // [bridge-riders] Nor up on a footbridge (its stairs, its
                // deck, a ring of decks): Harvey's flag, the cars under a
                // footbridge braked for the bikes wheeled over it, which the
                // deck, running a step beside the old crosswalk, put "on"
                // that crosswalk ("everyone is taking the footpath").
                let below = self.leg_in_tunnel(from, target, pos, true);
                let off_street = below || self.leg_raised(from, target);
                if rules && !off_street {
                    let reach = d.min(budget + LOOK_AHEAD);
                    if let Some(s) = self.rider_stop(id, &mut r, pos, dir, reach, late, (from, target), &path[*idx..], feet) {
                        if s.at <= budget {
                            // [r27-crossings] A place in the bike box is
                            // beside the bike line, toward the road's middle.
                            pos += dir * s.at.min(d) + Vec2::new(dir.y, -dir.x) * s.side;
                            stopped = Some(s.cr);
                            break;
                        }
                    }
                }
                // [rail-crossing] A level crossing with its lights on.
                if let Some((k, stop)) = self.rail_stop(pos, pos + dir * d.min(budget)).filter(|_| !off_street) {
                    pos = stop;
                    rail_wait = Some(k);
                    break;
                }
                if d <= budget {
                    if let Some(k) = self.walk.footbridge_deck(from, target) {
                        self.peds.uses.entry(k).or_default().bridge_bikes += 1;
                    }
                    pos = target;
                    *idx += 1;
                    budget -= d;
                } else {
                    pos += dir * budget;
                    budget = 0.0;
                }
            } else {
                pos = target;
                *idx += 1;
            }
        }
        let arrived = *idx >= path.len();
        let ridden_m = pos.distance(self.citizens[id].pos);
        let rode = ridden_m > 1e-3;
        // [r27-crossings] Standing, or inching up a queue: the stand goes on.
        if ridden_m > STAND_INCH_M {
            r.stood_since = 0;
        } else if r.stood_since == 0 {
            r.stood_since = self.clock.tick.max(1);
        }
        feet.ridden.insert(id);
        self.citizens[id].activity = act;
        {
            let c = &mut self.citizens[id];
            c.pos = pos;
            c.heading = heading;
        }
        if let Some(k) = rail_wait {
            self.note_rail_wait(k);
            feet.riders_waiting += 1;
            // [r18-bikes] At the front of a queue at the level crossing.
            r.queue = 1;
        }
        if stopped.is_some() {
            feet.riders_waiting += 1;
        } else if rode || arrived {
            // [r27-walkjam] Held still behind a rider at the same stop (two
            // on one point swap who is in front), the wait goes on: cleared
            // each such tick, no rider at the zebra over Signal Circus ever
            // reached `RIDER_YIELD_PATIENCE_TICKS` and the queue behind it grew to 99.
            r.waiting = None;
        }
        if arrived {
            self.peds.riders.remove(&id);
        } else {
            self.peds.riders.insert(id, r);
        }
        arrived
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

    /// A signalised crossroads with a few homes, everyone indoors and
    /// deciding nothing, so only the riders we set off move.
    fn town() -> World {
        town_with(&[])
    }

    /// `town` with extra arms from the junction out to each of `arms`.
    fn town_with(arms: &[Vec2]) -> World {
        let mut roads = vec![(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1), (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 1, 1)];
        roads.extend(arms.iter().map(|&a| (vec![Vec2::ZERO, a], 1, 1)));
        town_of(&roads)
    }

    /// `town` on these roads (points, lanes forward, lanes back).
    fn town_of(roads: &[(Vec<Vec2>, u8, u8)]) -> World {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        for (pts, f, b) in roads {
            w.add_road(pts, *f, *b);
        }
        w.add_zone(square(10.0, 10.0, 180.0), LandUse::Residential);
        run(&mut w, 8 * 60);
        let sites: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
        for id in sites {
            w.finish_construction(id);
        }
        let mut guard = 0;
        while w.citizens.len() < 4 && guard < 24 {
            run(&mut w, 60);
            guard += 1;
        }
        assert!(w.citizens.len() >= 4, "people moved in: {}", w.citizens.len());
        for c in w.citizens.values_mut() {
            if let Some(h) = c.home {
                c.activity = Activity::AtHome;
                c.inside = Some(h);
            }
            c.next_decision_tick = u64::MAX;
        }
        run(&mut w, 1);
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

    /// A signalised crosswalk across an arm of the crossroads: crossing,
    /// intersection, approach, the junction's centre, and the unit vector
    /// from the junction out along the arm.
    fn arm(w: &World) -> (u32, usize, usize, Vec2, Vec2) {
        let (cr, info) = w.peds.crossings.iter().enumerate().find(|(_, i)| i.signal.is_some()).expect("a signalised crosswalk");
        let (k, ap) = info.signal.unwrap();
        let c = &w.walk.crossings[cr];
        let centre = w.roads.node(c.node.unwrap()).pos;
        let out = (c.mid - centre).normalize();
        (cr as u32, k as usize, ap as usize, centre, out)
    }

    /// A bike path on the shoulder along the arm: `from` metres out to
    /// `to` metres out (negative: past the junction), riding toward `to`.
    fn shoulder(w: &World, centre: Vec2, out: Vec2, from: f32, to: f32) -> Vec<Vec2> {
        let d = if to < from { -out } else { out };
        let right = Vec2::new(-d.y, d.x);
        let sid = w.walk.crossings.iter().find(|c| c.node.is_some_and(|n| w.roads.node(n).pos.distance(centre) < 1.0) && (c.mid - centre).normalize().dot(out) > 0.9).map(|c| c.segment).unwrap();
        let off = right * (w.roads.segment(sid).half_width() - crate::roads::SHOULDER * 0.5);
        vec![centre + out * from + off, centre + out * to + off]
    }

    fn rider(w: &mut World, id: CitizenId, seed: u64, path: Vec<Vec2>) {
        w.peds.riders.remove(&id);
        let c = &mut w.citizens[id];
        c.seed = seed;
        c.age = 30;
        c.drunk = 0.0;
        c.inside = None;
        c.mode = TravelMode::Bike;
        c.pos = path[0];
        c.prev_pos = path[0];
        c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
        c.next_decision_tick = u64::MAX;
    }

    /// Run until the approach has just turned red.
    fn until_red(w: &mut World, k: usize, ap: usize) {
        let mut guard = 0;
        while !w.approach_green(k, ap) && guard < 400 {
            run(w, 1);
            guard += 1;
        }
        while w.approach_green(k, ap) && guard < 800 {
            run(w, 1);
            guard += 1;
        }
        assert!(!w.approach_green(k, ap), "the light turned red");
    }

    /// [r27-walkjam] `walker` out on crossing `cr` at `at` (stepped onto
    /// it, standing still there), as last tick's occupants say.
    fn on_crosswalk(w: &mut World, walker: CitizenId, cr: u32, at: Vec2) {
        let c = &mut w.citizens[walker];
        c.mode = TravelMode::Walk;
        c.pos = at;
        c.prev_pos = at;
        w.peds.walkers.insert(walker, crate::pedestrians::Walker { crossing: Some((cr, 1)), ..Default::default() });
        w.peds.occupants = vec![(cr, walker)];
    }

    /// Where a rider on `path` (a straight shoulder line) meets crossing `cr`.
    fn meets(w: &World, path: &[Vec2], cr: u32) -> Vec2 {
        let c = &w.walk.crossings[cr as usize];
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        let d = (path[1] - path[0]).normalize();
        let t = ray_hits(path[0], d, 1000.0, a, b).expect("the ride meets the crosswalk");
        path[0] + d * t
    }

    /// How far out along the arm a point is.
    fn out_of(p: Vec2, centre: Vec2, out: Vec2) -> f32 {
        (p - centre).dot(out)
    }

    #[test]
    fn a_cyclist_stops_at_the_red_before_the_crosswalk_and_goes_on_green() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let id = w.citizens.keys().next().unwrap();
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
        rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
        let (mut waited, mut passed_on) = (0, None);
        for _ in 0..300 {
            let green_before = w.approach_green(k, ap);
            run(&mut w, 1);
            let at = out_of(w.citizens[id].pos, centre, out);
            if w.peds.riders.get(&id).is_some_and(|r| r.waiting.is_some()) {
                waited += 1;
                assert!(at > mid_out + CROSSWALK_HALF, "waits short of the zebra: {at} m out, zebra at {mid_out}");
            }
            if passed_on.is_none() && at < mid_out {
                passed_on = Some(green_before || w.approach_green(k, ap));
            }
            if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
                break;
            }
        }
        assert!(waited >= 1, "had to wait at the red");
        assert_eq!(passed_on, Some(true), "went over on the green");
        assert_eq!(w.peds.red_lights_run_total, 0, "a cautious rider never runs the red");
        assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "arrived");
    }

    /// [r14-photofix] Three riders setting off together on one path (a
    /// household, a shop trip) rode on inside each other on one exact
    /// point, and riders meeting at a red light all stopped on its line
    /// (photo report 2026-11-22, finding 2). Now they queue a bike's length
    /// apart, leave one after another and keep the gap.
    #[test]
    fn cyclists_on_one_path_keep_a_gap_and_queue_at_the_red() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
        let cautious = seeds(|c, _| c > 0.85, 3);
        for (n, &id) in ids.iter().enumerate() {
            rider(&mut w, id, cautious[n], path.clone());
        }
        // [r18-motion] Of two in one place abreast (`bike_slot`).
        let apart = |w: &World| {
            let riding: Vec<(Vec2, u8)> = ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling()).map(|&id| (w.citizens[id].pos, w.rider_slot(id))).collect();
            let mut least = f32::MAX;
            for i in 0..riding.len() {
                for j in i + 1..riding.len() {
                    if riding[i].1 == riding[j].1 {
                        least = least.min(riding[i].0.distance(riding[j].0));
                    }
                }
            }
            least
        };
        // Set down on one point at the line, they wait there through the
        // red; once they have pulled apart they keep the gap.
        let (mut queued, mut spread) = (false, false);
        for t in 0..400 {
            run(&mut w, 1);
            if spread {
                assert!(apart(&w) >= FOLLOW_GAP - 0.05, "tick {t}: two riders {} m apart", apart(&w));
            }
            spread |= apart(&w) >= FOLLOW_GAP - 0.05;
            if ids.iter().all(|&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01) {
                queued = true;
            }
            if ids.iter().all(|&id| !w.citizens[id].activity.is_traveling()) {
                break;
            }
        }
        assert!(queued, "all three stood in a queue at the red");
        assert!(spread, "they pulled apart");
        assert!(ids.iter().all(|&id| !w.citizens[id].activity.is_traveling()), "all three got there");
    }

    /// [r18-motion] A column of riders a gap apart rides on together,
    /// whichever of them the tick moves first. Measured from where the one
    /// ahead stood, the riders behind one not yet moved stood "held" until
    /// their patience ran out and then rode through each other: Harvey's
    /// bike jams of 2026-11-26 (columns of a hundred standing in pulses).
    #[test]
    fn a_column_of_riders_rides_on_together_whoever_moves_first() {
        let mut w = town();
        let (_, _, _, centre, out) = arm(&w);
        let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
        let path = shoulder(&w, centre, out, 60.0, 290.0);
        let dir = (path[1] - path[0]).normalize();
        let cautious = seeds(|c, _| c > 0.5, 4);
        // The first id (moved first each tick) at the back.
        for (n, &id) in ids.iter().enumerate() {
            let start = path[0] + dir * (n as f32 * (FOLLOW_GAP + 0.2));
            rider(&mut w, id, cautious[n], vec![start, path[1]]);
        }
        let speed = w.config.bike_speed;
        run(&mut w, 1);
        // Over five ticks every rider of the column keeps going: none
        // stands while those ahead ride on (before, each stood "held"
        // for six ticks behind one not yet moved).
        let start: Vec<Vec2> = ids.iter().map(|&id| w.citizens[id].pos).collect();
        for t in 0..5 {
            run(&mut w, 1);
            for &id in &ids {
                let c = &w.citizens[id];
                assert!(c.pos.distance(c.prev_pos) > 0.5, "tick {t}: {id:?} stood");
            }
        }
        for (k, &id) in ids.iter().enumerate() {
            let rode = w.citizens[id].pos.distance(start[k]);
            assert!(rode > speed * 5.0 * 0.6, "{id:?} rode {rode} m in five ticks");
        }
        let mut least = f32::MAX;
        for i in 0..ids.len() {
            for j in i + 1..ids.len() {
                if w.rider_slot(ids[i]) == w.rider_slot(ids[j]) {
                    least = least.min(w.citizens[ids[i]].pos.distance(w.citizens[ids[j]].pos));
                }
            }
        }
        assert!(least >= FOLLOW_GAP - 0.05, "kept the gap: {least} m");
    }

    /// [r4-hunger] Coming into a signalised junction along a one-way
    /// street out of it (on its pavement), no light faces the rider: no
    /// lane comes in that way and no phase serves it. They used to wait for
    /// that arm's green, which never comes; 2,200 riders stood at such a T
    /// in Harvey's day-62 city until they starved and left. Now they go in
    /// a gap in the cross traffic.
    #[test]
    fn a_cyclist_coming_in_against_a_one_way_is_not_held_for_good() {
        let mut w = town_of(&[
            (vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1),
            (vec![Vec2::new(0.0, -300.0), Vec2::ZERO], 1, 1),
            (vec![Vec2::ZERO, Vec2::new(0.0, 300.0)], 1, 0),
        ]);
        let (cr, k, ap) = w
            .peds
            .crossings
            .iter()
            .enumerate()
            .find_map(|(cr, i)| i.signal.filter(|&(k, ap)| w.approach_unlit(k as usize, ap as usize)).map(|(k, ap)| (cr as u32, k as usize, ap as usize)))
            .expect("a signalised junction with an arm no light faces (the one-way out)");
        assert!(!(0..400).any(|_| {
            run(&mut w, 1);
            w.approach_green(k, ap)
        }), "that arm is never green");
        let c = &w.walk.crossings[cr as usize];
        let centre = w.roads.node(c.node.unwrap()).pos;
        let out = (c.mid - centre).normalize();
        let mid_out = out_of(c.mid, centre, out);
        let id = w.citizens.keys().next().unwrap();
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -80.0);
        rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
        for _ in 0..600 {
            run(&mut w, 1);
            if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
                break;
            }
        }
        assert!(out_of(w.citizens[id].pos, centre, out) < -60.0 || !matches!(w.citizens[id].activity, Activity::Traveling { .. }), "rode through the junction: {} m out", out_of(w.citizens[id].pos, centre, out));
        assert_eq!(w.peds.red_lights_run_total, 0, "and ran no light doing it");
    }

    #[test]
    fn a_cyclist_gives_way_to_a_walker_on_the_crosswalk() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        // Leaving the junction along this arm (no light applies that way):
        // over the zebra while someone is on it.
        let mut ids = w.citizens.keys();
        let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
        let _ = (k, ap);
        let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
        let at = meets(&w, &path, cr);
        rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
        for _ in 0..4 {
            on_crosswalk(&mut w, walker, cr, at);
            run(&mut w, 1);
            let at = out_of(w.citizens[id].pos, centre, out);
            assert!(at < mid_out - CROSSWALK_HALF, "held short of the occupied zebra: {at} m out, zebra at {mid_out}");
        }
        run(&mut w, 3);
        assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. }), "rode on once the zebra was clear");
    }

    /// [r27-walkjam] Riding along the street over a crosswalk, a rider
    /// gives way to someone out on it in the rider's own way, not to people
    /// across the street at its far end, nor to those waiting at its kerb:
    /// a zebra over Signal Circus (eight lanes) always had someone on it,
    /// and 99 riders stood behind it on Harvey's DC2.
    #[test]
    fn a_cyclist_rides_on_past_walkers_out_of_its_way() {
        let mut w = town();
        let (cr, _, _, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let mut ids = w.citizens.keys();
        let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
        let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
        let at = meets(&w, &path, cr);
        // The far end of the crosswalk: the other side of the street.
        let c = &w.walk.crossings[cr as usize];
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        let far = if a.distance(at) > b.distance(at) { a } else { b };
        assert!(far.distance(at) > YIELD_REACH + 1.0, "a crosswalk wider than a lane: {}", far.distance(at));
        rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path.clone());
        for _ in 0..3 {
            on_crosswalk(&mut w, walker, cr, far);
            run(&mut w, 1);
        }
        assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF, "rode on past the walker across the street");
        // One waiting at the kerb right beside the ride is not in the road.
        rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
        for _ in 0..3 {
            on_crosswalk(&mut w, walker, cr, at);
            w.peds.walkers.insert(walker, crate::pedestrians::Walker { waiting: Some((cr, 1, 0)), ..Default::default() });
            run(&mut w, 1);
        }
        assert!(out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF, "rode on past one waiting at the kerb");
    }

    /// [r27-walkjam] Riders queued on one point at a crosswalk someone
    /// stays on keep counting their wait while one in front of them is the
    /// one held: each goes through after `RIDER_YIELD_PATIENCE_TICKS`, not one in turn
    /// for good. Cleared every tick a rider was held by another on the
    /// same point, no rider at the zebra over Signal Circus ever went.
    #[test]
    fn riders_stacked_at_a_busy_crosswalk_all_get_through() {
        let mut w = town();
        let (cr, _, _, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
        assert_eq!(ids.len(), 4);
        let walker = ids[3];
        let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
        let at = meets(&w, &path, cr);
        for (k, &id) in ids[..3].iter().enumerate() {
            rider(&mut w, id, seeds(|c, _| c < 0.1, 3)[k], path.clone());
        }
        let mut through = 0;
        for t in 0..40u64 {
            on_crosswalk(&mut w, walker, cr, at);
            run(&mut w, 1);
            through = ids[..3].iter().filter(|&&id| out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. })).count();
            if through == 3 {
                assert!(t >= RIDER_YIELD_PATIENCE_TICKS - 1, "gave way first ({t} ticks)");
                break;
            }
        }
        assert_eq!(through, 3, "all three riders got past the walker standing on the crosswalk");
    }

    /// [r27-walkjam] A rider waiting at a crosswalk who is held a tick by
    /// another that came up onto the same point (a lower id goes first)
    /// keeps its wait: on Harvey's DC2 each newcomer at the zebra over
    /// Signal Circus wiped the wait of the one before, none reached
    /// `RIDER_YIELD_PATIENCE_TICKS`, and the queue behind grew to 99.
    #[test]
    fn a_rider_held_at_the_stop_keeps_its_wait() {
        let mut w = town();
        let (cr, _, _, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let mut ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
        ids.sort();
        let (low, high, walker) = (ids[0], ids[1], ids[2]);
        let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
        let at = meets(&w, &path, cr);
        let dir = (path[1] - path[0]).normalize();
        let stop = at - dir * (CROSSWALK_HALF + STOP_SHORT);
        let tick = w.clock.tick;
        for (id, k) in [(high, 1u64), (low, 2)] {
            rider(&mut w, id, seeds(|c, _| c < 0.1, 2)[k as usize - 1], vec![stop, path[1]]);
        }
        // Both on the stop point, in one place abreast; the higher id has
        // waited three ticks, the lower one has just come up.
        let lane_low = 0;
        let lane_high = bike_slot(low, 0) ^ bike_slot(high, 0);
        w.peds.riders.insert(high, Rider { waiting: Some((cr, tick - 3)), lane: lane_high, ..Default::default() });
        w.peds.riders.insert(low, Rider { waiting: Some((cr, tick)), lane: lane_low, queue: 0, ..Default::default() });
        assert_eq!(w.rider_slot(low), w.rider_slot(high));
        on_crosswalk(&mut w, walker, cr, at);
        run(&mut w, 1);
        let r = w.peds.riders[&high];
        assert_eq!(r.waiting.map(|x| x.1), Some(tick - 3), "kept its wait: {r:?}");
    }

    /// [r27-walkjam] A rider crossing a street on a footpath's line does not
    /// stop at a closed crosswalk laid beside an open one (a footbridge's
    /// old crosswalk 2 m from the new): a driver standing there for the
    /// riders on the open one is no reason to hold back in the road before
    /// it. At Harvey's DC2 (-5,624) 140 bikes stood so, and the cars.
    #[test]
    fn a_rider_crossing_ignores_a_closed_twin_crosswalk() {
        let mut w = town();
        let (cr, _, _, _, _) = arm(&w);
        let open = w.walk.crossings[cr as usize].clone();
        let (s0, s1) = w.roads.segment_points(open.segment);
        let along = (s1 - s0).normalize();
        let mut twin = open.clone();
        twin.closed = true;
        twin.mid += along * 2.0;
        w.walk.crossings.push(twin);
        let twin_cr = (w.walk.crossings.len() - 1) as u32;
        w.refresh_crossings_now();
        // A car before the crosswalks, standing for good, held by the twin.
        let (l, s) = w.peds.crossings[twin_cr as usize].lanes[0];
        let driver = w.citizens.keys().next().unwrap();
        let car = w.traffic.spawn_car(driver, None, vec![l], (s - 5.0).max(0.0), s + 20.0, 0);
        {
            let c = &mut w.traffic.cars[car];
            c.v = 0.0;
            c.stalled = 900.0;
            c.wait = crate::traffic::Wait::Yield;
        }
        let mut holds = std::collections::BTreeMap::new();
        holds.insert(l, vec![crate::traffic::Hold { s: s - 1.0, depth: 4.0, crossing: twin_cr }]);
        w.traffic.peds.holds = holds;
        assert!(w.driver_held_by_crossing_for(twin_cr, crate::crossing_rule::ZEBRA_PATIENCE_S), "the twin holds the driver");
        // A rider about to cross the street on the open crosswalk's line.
        let (a, b) = (w.walk.nodes[open.a as usize].pos, w.walk.nodes[open.b as usize].pos);
        let dir = (b - a).normalize();
        let id = w.citizens.keys().nth(1).unwrap();
        let mut r = crate::pedestrians::Rider::default();
        let pos = a - dir * 1.5;
        let mut feet = w.feet_begin();
        let stop = w.rider_stop(id, &mut r, pos, dir, 10.0, false, (pos - dir * 20.0, b + dir * 20.0), &[], &mut feet).map(|s| s.cr);
        assert_ne!(stop, Some(twin_cr), "no stop for the closed twin (the open one's light may stop it)");
    }

    /// [walk-networks] A rider gives way to people on a crossing, not to
    /// another bike standing on it: two bikes each waiting for the other's
    /// crossing locked a roundabout in Harvey's city for days.
    #[test]
    fn a_cyclist_does_not_wait_for_another_bike_on_the_crosswalk() {
        let mut w = town();
        let (cr, _, _, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let mut ids = w.citizens.keys();
        let (id, other) = (ids.next().unwrap(), ids.next().unwrap());
        let path = shoulder(&w, centre, out, mid_out - 6.0, mid_out + 60.0);
        rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
        // The other is a cyclist standing on the zebra.
        let at = w.walk.crossings[cr as usize].mid;
        {
            let o = &mut w.citizens[other];
            o.mode = TravelMode::Bike;
            o.inside = None;
            o.pos = at;
            o.prev_pos = at;
            o.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path: vec![at], idx: 0 };
        }
        let mut passed = false;
        for _ in 0..6 {
            w.peds.occupants = vec![(cr, other)];
            w.citizens[other].mode = TravelMode::Bike;
            run(&mut w, 1);
            passed |= out_of(w.citizens[id].pos, centre, out) > mid_out + CROSSWALK_HALF || !matches!(w.citizens[id].activity, Activity::Traveling { .. });
        }
        assert!(passed, "rode over a zebra only a bike stood on");
    }

    /// [review] At a five-arm junction a neighbouring arm's crosswalk lies
    /// within 45 degrees of a rider coming in; the rider obeyed both lights,
    /// which are never green together, and waited for good (a thousand
    /// riders held at one junction starved and left town).
    #[test]
    fn a_cyclist_gets_through_a_five_arm_junction_from_every_arm() {
        let diag = Vec2::from_angle(35f32.to_radians()) * 300.0;
        let mut w = town_with(&[diag]);
        let node = w.walk.crossings.iter().filter_map(|c| c.node).find(|n| w.roads.node(*n).pos.length() < 1.0).expect("the junction");
        let centre = w.roads.node(node).pos;
        let arms: Vec<(u32, Vec2)> = w.walk.crossings.iter().enumerate().filter(|(i, c)| c.node == Some(node) && w.peds.crossings.get(*i).is_some_and(|x| x.signal.is_some())).map(|(i, c)| (i as u32, (c.mid - centre).normalize())).collect();
        assert_eq!(arms.len(), 5, "five signalised crosswalks");
        let id = w.citizens.keys().next().unwrap();
        let seed = seeds(|c, _| c > CAUTIOUS, 1)[0];
        for (cr, out) in arms {
            let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
            // In along this arm and straight on past the centre.
            let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 6.0, -12.0);
            rider(&mut w, id, seed, path);
            let mut ticks = 0;
            while matches!(w.citizens[id].activity, Activity::Traveling { .. }) && ticks < 600 {
                run(&mut w, 1);
                ticks += 1;
            }
            assert!(!matches!(w.citizens[id].activity, Activity::Traveling { .. }), "a rider in along {out:?} got through within ten minutes (held at {:?})", w.citizens[id].pos);
            w.citizens[id].activity = Activity::Idle;
        }
        assert_eq!(w.peds.red_lights_run_total, 0, "lawfully");
    }

    #[test]
    fn cautious_cyclists_never_run_reds_and_rebels_sometimes_do() {
        let trials = |seeds: &[u64]| {
            let mut w = town();
            let (cr, k, ap, centre, out) = arm(&w);
            let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
            let id = w.citizens.keys().next().unwrap();
            for &seed in seeds {
                until_red(&mut w, k, ap);
                let path = shoulder(&w, centre, out, mid_out + 8.0, -80.0);
        rider(&mut w, id, seed, path);
                run(&mut w, 3);
                w.citizens[id].activity = Activity::Idle;
                w.peds.riders.remove(&id);
            }
            w.peds.red_lights_run_total
        };
        assert_eq!(trials(&seeds(|c, _| c > CAUTIOUS, 20)), 0, "the cautious wait");
        // [r27-crossings] Cyclists obey the signals: running a red is a
        // rare offence (Harvey's DC2: 2,193 a day before).
        let bold = trials(&seeds(|c, h| c < 0.15 && h > 0.8, 30));
        assert!(bold <= 2, "even rebels all but never run a red: {bold} of 30");
    }

    /// [r27-crossings] Flag 19: once inside a junction a rider clears it.
    /// Set down in the middle of the crossroads heading for an arm whose
    /// approach is red, it rides out, never waiting inside.
    #[test]
    fn a_cyclist_inside_a_junction_clears_it_on_a_red() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let id = w.citizens.keys().next().unwrap();
        // From just past the middle out over this arm's crosswalk (the
        // shoulder line, riding out: the arm's light faces riders coming in,
        // so this is a rider who came in on another arm's green).
        let mut path = shoulder(&w, centre, -out, -2.0, -(mid_out + 30.0));
        path[0] = centre + (path[0] - centre) * 0.3;
        assert!(w.in_junction_box(path[0]), "set down inside the junction");
        rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
        for t in 0..6 {
            run(&mut w, 1);
            let c = &w.citizens[id];
            if !c.activity.is_traveling() {
                break;
            }
            assert!(!(w.in_junction_box(c.pos) && c.pos.distance(c.prev_pos) < 0.01), "tick {t}: stood inside the junction at {:?}", c.pos);
        }
    }

    /// [r27-crossings] Inside a junction a rider riding out over an arm's
    /// crosswalk still gives way to a walker in its path there (it rode
    /// through them after one tick before).
    #[test]
    fn a_cyclist_leaving_a_junction_gives_way_to_a_walker_in_its_path() {
        let mut w = town();
        let (cr, _, _, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let mut ids = w.citizens.keys();
        let (id, walker) = (ids.next().unwrap(), ids.next().unwrap());
        let mut path = shoulder(&w, centre, out, 1.0, mid_out + 60.0);
        path[0] = centre + (path[0] - centre) * 0.5;
        assert!(w.in_junction_box(path[0]), "set down inside the junction");
        let at = meets(&w, &path, cr);
        rider(&mut w, id, seeds(|c, _| c < 0.1, 1)[0], path);
        for t in 0..3 {
            on_crosswalk(&mut w, walker, cr, at);
            run(&mut w, 1);
            let o = out_of(w.citizens[id].pos, centre, out);
            assert!(o < mid_out - CROSSWALK_HALF, "tick {t}: held short of the walker: {o} m out, crosswalk at {mid_out}");
        }
    }

    /// [r27-crossings] Flag 19: riders waiting at a red stand a bike's
    /// length apart, not drawn on one spot.
    #[test]
    fn riders_waiting_at_a_red_queue_a_bike_length_apart() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let cautious = seeds(|c, _| c > 0.85, 40);
        let ids: Vec<CitizenId> = w.citizens.keys().take(6).collect();
        // One after another up to the line, a tick apart.
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 30.0, -80.0);
        for (n, &id) in ids.iter().enumerate() {
            rider(&mut w, id, cautious[n], path.clone());
            run(&mut w, 1);
        }
        let mut most = 0;
        for _ in 0..12 {
            run(&mut w, 1);
            if w.approach_green(k, ap) {
                break;
            }
            let standing: Vec<(Vec2, u8)> = ids.iter().filter(|&&id| w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01).map(|&id| (w.citizens[id].pos, w.rider_slot(id))).collect();
            most = most.max(standing.len());
            // One behind the other in a place abreast (the bike line, or a
            // column of the bike box beside it), a bike's length apart.
            let d = (path[1] - path[0]).normalize();
            for i in 0..standing.len() {
                for j in i + 1..standing.len() {
                    let rel = standing[i].0 - standing[j].0;
                    if standing[i].1 == standing[j].1 && rel.perp_dot(d).abs() < BIKE_BOX_COLUMN_M * 0.5 {
                        let gap = rel.length();
                        assert!(gap >= FOLLOW_GAP - 0.3, "two waiting riders in one place abreast {gap} m apart");
                    }
                }
            }
        }
        assert!(most >= 2 || w.approach_green(k, ap), "riders queued at the red: at most {most} stood at once");
    }

    /// The point `v` metres out along the arm on a straight shoulder `path`.
    fn on_path(path: &[Vec2], centre: Vec2, out: Vec2, v: f32) -> Vec2 {
        let d = (path[1] - path[0]).normalize();
        path[0] + d * ((out_of(path[0], centre, out) - v) / -d.dot(out))
    }

    /// Two riders standing at `at`, one in each place abreast (set back
    /// there before every tick, as a queue standing still would be).
    fn stand(w: &mut World, ids: &[CitizenId], at: Vec2, d: Vec2) {
        for (n, &b) in ids.iter().enumerate() {
            rider(w, b, 7 + n as u64, vec![at, at + d * 200.0]);
            if w.rider_slot(b) as usize != n % 2 {
                let (caution, hedonism) = driver_traits(7 + n as u64);
                w.peds.riders.insert(b, Rider { caution, hedonism, lane: 1, ..Default::default() });
            }
        }
    }

    /// [r27-crossings] Flag 19, don't block the box: with riders standing
    /// just past the far side of the junction in both places abreast, a
    /// rider with the green waits at its own stop line, never inside the
    /// junction; once there is room it rides on.
    #[test]
    fn a_rider_waits_at_the_stop_line_while_the_far_side_of_the_junction_is_full() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        let mut guard = 0;
        while !w.approach_green(k, ap) && guard < 400 {
            run(&mut w, 1);
            guard += 1;
        }
        let ids: Vec<CitizenId> = w.citizens.keys().take(3).collect();
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 8.0, -80.0);
        let d = (path[1] - path[0]).normalize();
        let far = on_path(&path, centre, out, -(mid_out + CROSSWALK_HALF + 1.0));
        rider(&mut w, ids[0], seeds(|c, _| c > 0.85, 1)[0], path);
        let mut held_on_green = 0;
        // Within its patience (`BOX_PATIENCE_TICKS`).
        for t in 0..BOX_PATIENCE_TICKS - 1 {
            stand(&mut w, &ids[1..], far, d);
            let green = w.approach_green(k, ap);
            run(&mut w, 1);
            let c = &w.citizens[ids[0]];
            assert!(!w.in_junction_box(c.pos), "tick {t}: rode into the junction with no room past it, at {:?}", c.pos);
            assert!(out_of(c.pos, centre, out) > mid_out + CROSSWALK_HALF - 0.1, "tick {t}: stands at its own stop line");
            if green && c.pos.distance(c.prev_pos) < 0.01 {
                held_on_green += 1;
            }
        }
        assert!(held_on_green >= 1, "held at the line on a green for want of room");
        // The far side clears: on it goes.
        for &b in &ids[1..] {
            w.citizens[b].activity = Activity::Idle;
            w.peds.riders.remove(&b);
        }
        let mut passed = false;
        for _ in 0..120 {
            run(&mut w, 1);
            let c = &w.citizens[ids[0]];
            if !c.activity.is_traveling() || out_of(c.pos, centre, out) < -(mid_out + CROSSWALK_HALF + 2.0) {
                passed = true;
                break;
            }
        }
        assert!(passed, "rode on once there was room");
    }

    /// [r27-crossings] The bike box: riders waiting at a red fill the
    /// place in front of the cars beside the bike line, so the queue on the
    /// line is shorter, and nobody stands inside the junction.
    #[test]
    fn riders_at_a_red_fill_the_bike_box_beside_the_line() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let cautious = seeds(|c, _| c > 0.85, 40);
        let ids: Vec<CitizenId> = w.citizens.keys().take(6).collect();
        let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 30.0, -80.0);
        let d = (path[1] - path[0]).normalize();
        for (n, &id) in ids.iter().enumerate() {
            rider(&mut w, id, cautious[n], path.clone());
            run(&mut w, 1);
        }
        let (mut in_box, mut deepest) = (0, 0.0f32);
        for _ in 0..4 {
            if w.approach_green(k, ap) {
                break;
            }
            run(&mut w, 1);
            for &id in &ids {
                let c = &w.citizens[id];
                if !c.activity.is_traveling() || c.pos.distance(c.prev_pos) > 0.01 {
                    continue;
                }
                assert!(!w.in_junction_box(c.pos), "a waiting rider stood inside the junction");
                let side = (c.pos - path[0]).perp_dot(d).abs();
                if side > BIKE_BOX_COLUMN_M - 0.2 {
                    in_box += 1;
                }
                deepest = deepest.max(out_of(c.pos, centre, out) - (mid_out + CROSSWALK_HALF));
            }
        }
        assert!(in_box >= 1 || w.approach_green(k, ap), "riders took places in the bike box");
        // Six riders, two abreast, on the line alone stand three deep (6 m
        // back); with the box beside it, at most two.
        assert!(deepest < STOP_SHORT + 2.0 * FOLLOW_GAP + 0.2, "the queue reached {deepest} m back");
    }

    /// [r27-crossings] A rider's stand (`Rider::stood_since`) runs from
    /// when it came to a stand in a queue, through inching up it, to when
    /// it rides on: at a crossing taken as a walker that is how long it has
    /// waited for it.
    #[test]
    fn a_rider_in_a_queue_keeps_its_stand_time_until_it_rides_on() {
        let mut w = town();
        let (cr, k, ap, centre, out) = arm(&w);
        let mid_out = out_of(w.walk.crossings[cr as usize].mid, centre, out);
        until_red(&mut w, k, ap);
        let cautious = seeds(|c, _| c > 0.85, 10);
        let ids: Vec<CitizenId> = w.citizens.keys().take(4).collect();
        let mut since: std::collections::HashMap<CitizenId, u64> = Default::default();
        let check = |w: &World, since: &mut std::collections::HashMap<CitizenId, u64>| {
            for &id in &ids {
                let Some(r) = w.peds.riders.get(&id) else { continue };
                if w.citizens[id].activity.is_traveling() && w.citizens[id].pos.distance(w.citizens[id].prev_pos) < 0.01 {
                    assert!(r.stood_since > 0, "a standing rider has a stand time");
                    let first = *since.entry(id).or_insert(r.stood_since);
                    assert_eq!(r.stood_since, first, "the stand time holds while it stands");
                }
            }
        };
        // All four set off at once, a few metres apart, just short of the line.
        for (n, &id) in ids.iter().enumerate() {
            let path = shoulder(&w, centre, out, mid_out + CROSSWALK_HALF + 4.0 + 3.0 * n as f32, -80.0);
            rider(&mut w, id, cautious[n], path);
        }
        while !w.approach_green(k, ap) {
            run(&mut w, 1);
            check(&w, &mut since);
        }
        assert!(!since.is_empty(), "riders stood at the red");
        let mut rode = 0;
        for _ in 0..6 {
            run(&mut w, 1);
            for &id in &ids {
                let c = &w.citizens[id];
                if c.activity.is_traveling() && c.pos.distance(c.prev_pos) > STAND_INCH_M + 0.1 {
                    assert_eq!(w.peds.riders[&id].stood_since, 0, "riding on ends the stand");
                    rode += 1;
                }
            }
        }
        assert!(rode >= 1, "riders rode on at the green");
    }

    /// [r27-crossings] A two-stage left turn at a big signalled junction
    /// (three lanes each way): over on its own green to the turn box, where
    /// it waits for the cross street's green, then on. A turn to the kerb
    /// side is one curve as before.
    #[test]
    fn a_cyclist_turns_across_a_big_junction_in_two_stages() {
        let mut w = town_of(&[(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 3, 3), (vec![Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)], 3, 3)]);
        let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).unwrap() as u32);
        let centre = Vec2::ZERO;
        let mut two_stage = Vec::new();
        for to in [Vec2::new(0.0, -300.0), Vec2::new(0.0, 300.0)] {
            let nodes = w.roads.foot_path(near(&w, Vec2::new(-300.0, 0.0)), near(&w, to)).unwrap();
            let path = w.route_path(&nodes, TravelMode::Bike);
            let turn = (1..path.len() - 1).find(|&i| w.turn_box(path[i - 1], path[i], path[i + 1]).is_some());
            two_stage.push((path, turn));
        }
        assert_eq!(two_stage.iter().filter(|x| x.1.is_some()).count(), 1, "one of the two turns (the one across the traffic) is in two stages");
        let (path, v) = two_stage.into_iter().find_map(|(p, t)| t.map(|i| (p.clone(), p[i]))).unwrap();
        let (cross_cr, ck, cap) = {
            let i = path.iter().position(|&p| p == v).unwrap();
            w.turn_box(path[i - 1], v, path[i + 1]).unwrap()
        };
        assert!(w.walk.crossings[cross_cr as usize].node.is_some());
        assert!(v.distance(centre) < 20.0, "the turn box is at the junction");
        assert!(!w.in_junction_box(v), "the turn box is in the junction's corner, out of the way through it");
        // In on the west arm's green.
        let (_, k, ap) = w.junction_signal_towards(near(&w, centre), Vec2::NEG_X).expect("the west arm has lights");
        let mut guard = 0;
        while !w.approach_green(k, ap) && guard < 400 {
            run(&mut w, 1);
            guard += 1;
        }
        let start = path.iter().position(|p| p.distance(centre) < 40.0).unwrap();
        let id = w.citizens.keys().next().unwrap();
        rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path[start..].to_vec());
        let mut waited = 0;
        let mut arrived = false;
        for t in 0..200 {
            let cross_green = w.approach_green(ck, cap);
            run(&mut w, 1);
            let c = &w.citizens[id];
            if !c.activity.is_traveling() {
                arrived = true;
                break;
            }
            if c.pos.distance(c.prev_pos) < 0.01 {
                assert!(!w.in_junction_box(c.pos), "tick {t}: stood in the junction at {:?}", c.pos);
                if c.pos.distance(v) < 0.5 {
                    assert!(!cross_green || !w.approach_green(ck, cap), "tick {t}: waited in the turn box on the cross street's green");
                    waited += 1;
                }
            }
        }
        assert!(waited >= 1, "waited in the turn box for the cross street's green");
        assert!(arrived, "and rode on to the end");
    }

    /// [trip-review] Over a left turn at the crossroads a rider's heading
    /// only ever swings one way (it used to flip round on a short leg of
    /// the path: forward past the junction and back).
    #[test]
    fn a_cyclist_rides_a_turn_with_a_heading_that_never_swings_back() {
        let mut w = town();
        let near = |w: &World, p: Vec2| NodeId(w.roads.nodes.iter().position(|n| n.pos.distance(p) < 1.0 && !n.segments.is_empty()).unwrap() as u32);
        for (from, to) in [(Vec2::new(-300.0, 0.0), Vec2::new(0.0, -300.0)), (Vec2::new(-300.0, 0.0), Vec2::new(0.0, 300.0))] {
            let nodes = w.roads.foot_path(near(&w, from), near(&w, to)).unwrap();
            let path = w.route_path(&nodes, TravelMode::Bike);
            let turn = (path[1] - path[0]).angle_to(path[path.len() - 1] - path[path.len() - 2]);
            let id = w.citizens.keys().next().unwrap();
            rider(&mut w, id, seeds(|c, _| c > 0.85, 1)[0], path);
            w.citizens[id].heading = 0.0;
            let mut last = 0.0f32;
            for _ in 0..200 {
                run(&mut w, 1);
                if !matches!(w.citizens[id].activity, Activity::Traveling { .. }) {
                    break;
                }
                let h = w.citizens[id].heading;
                let swing = (h - last + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                assert!(swing * turn.signum() > -0.01, "{from} to {to}: the heading swung back {:.1} degrees", swing.to_degrees());
                last = h;
            }
        }
    }
}

#[cfg(test)]
impl World {
    /// [r25-roadfix] `rider_stop` for the tests in `world/r25_roadfix_tests.rs`:
    /// whether the rider stops, and the claims go to `feet`.
    pub(super) fn rider_stop_for_tests(&mut self, id: CitizenId, r: &mut Rider, pos: Vec2, dir: Vec2, reach: f32, leg: (Vec2, Vec2), feet: &mut Feet) -> bool {
        self.rider_stop(id, r, pos, dir, reach, false, leg, &[], feet).is_some()
    }
}
