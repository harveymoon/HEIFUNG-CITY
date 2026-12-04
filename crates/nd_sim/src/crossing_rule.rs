//! [r27-crossings] The one rule for a person crossing a street on foot
//! terms, and the one rule for a driver giving way to a person.
//!
//! Walkers cross streets only at crossings: at a junction's crosswalk on
//! its walk light, at a push-button crossing on its light, at a zebra in a
//! lawful gap, at an unmarked crossing (a dead end, a roundabout's lanes)
//! in a gap long enough to get over; a jaywalk (`CrossingKind::Jay`, on a
//! route only someone ready to jaywalk plans: `World::walk_route_for`)
//! only over a quiet street, in a gap they like. Nobody crosses a
//! signalled crossing against its light, and nobody steps out with lights
//! and sirens coming. A cyclist uses this rule only where its route leaves
//! a footpath straight across a street like a walker (`world/riders.rs`,
//! the "across" case); on the road a cyclist is a vehicle and keeps the
//! road's rules (its own approach's signal, giving way like a car), which
//! are not here.
//!
//! The driver's side (`person_in_lane`): a driver stops for a walker or a
//! rider only while that person is in its lane, or has it still to cross on
//! their way over, and lets go the moment they are clear of it; never for
//! someone who has crossed its lane already, someone waiting on the far
//! side, or someone already gone off down the street.
//!
//! Before this, walkers (`may_cross`) and riders (`rider_stop`) each had a
//! copy of these rules that had drifted apart (riders ignored buttons,
//! sirens and the unmarked crossings' longer gap; two `ZEBRA_PATIENCE`
//! constants, one in seconds and one in ticks), and drivers held every
//! lane of a crossing while anyone was anywhere on it (about 72% of all
//! give-way time on Harvey's DC2, a third of it for someone 7 m or more
//! from the car's lane). The constants carry their units in their names.

use glam::Vec2;

/// Seconds of clear road a lawful crosser wants before stepping onto a
/// crossing: drivers further off than that can stop for them.
pub const LAWFUL_GAP_S: f32 = 1.6;
/// [w1-roads] Seconds a driver waits at a zebra with no lights before the
/// people coming up to it hold back and let the queue through.
pub const ZEBRA_PATIENCE_S: f32 = 20.0;
/// [w1-roads] Seconds a car stands at the line before the people about to
/// cross an unmarked crossing leave it the road (sooner than that it is
/// only pulling up).
pub const GREEN_WAIT_S: f32 = 5.0;
/// [r4-hunger] Ticks a crosser holds back for a driver standing at a
/// crossing with no lights before taking it for stuck in a jam and going
/// between the cars.
pub const JAM_WALK_THROUGH_TICKS: u64 = 4;
/// [r23-roads] Seconds a driver stands held by people on a signalised
/// crosswalk (turning across it on its green) before those coming up leave
/// it a gap.
pub const TURN_GAP_WAIT_S: f32 = 30.0;
/// A car this many metres before the crossing is the one waiting at it.
pub const ZEBRA_WAIT_REACH_M: f32 = 14.0;
/// [r27-walkjam] Ticks at a crossing without lights before taking it for
/// one that will not open (plan round it once, or step out in a lawful gap).
pub const WALK_STUCK_TICKS: u64 = 10;
/// [r27-walkjam] The same at a crossing with walk lights.
pub const WALK_STUCK_SIGNAL_TICKS: u64 = 40;
/// Cars crawling slower than this (m/s) across a crossing with the walk
/// light on are a jam to weave through, not traffic to wait for.
pub const JAM_CRAWL_MPS: f32 = 2.0;
/// Vehicles slower than this (m/s) are standing, not coming.
pub const MOVING_MPS: f32 = 0.5;
/// [r27-crossings] A jaywalk only over a street of at most this many
/// lanes (both ways together): a quiet street.
pub const JAY_QUIET_LANES: u8 = 2;

/// [r27-crossings] Half the width of a traffic lane, metres.
pub const LANE_HALF_M: f32 = 1.75;
/// [r27-crossings] Half a person's width (or a bike's), metres.
pub const BODY_HALF_M: f32 = 0.45;
/// [r27-crossings] How far along the lane beyond the crossing's own depth
/// someone still counts as on it (a walker at the zebra's edge), metres.
pub const STRIP_SLACK_M: f32 = 1.0;

/// What controls a crossing, as the person at its kerb sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// A jaywalk: not a crossing at all.
    Jay {
        /// Lanes of the street, both ways together.
        lanes: u8,
    },
    /// A junction's crosswalk with signals: `walk` is its walk light.
    Signal { walk: bool },
    /// A push-button crossing: `walk` is its light.
    Button { walk: bool },
    /// A painted zebra with no lights.
    Zebra,
    /// Unmarked (a dead end, a roundabout's lanes, a closed crosswalk):
    /// nobody gives way; `across_m` is how far it is to the far kerb.
    Unmarked { across_m: f32 },
}

/// The person crossing.
#[derive(Clone, Copy, Debug)]
pub struct Crosser {
    pub caution: f32,
    pub late: bool,
    /// How much bigger a gap looks to them than it is (1: sober).
    pub gap_seen: f32,
    /// How fast they get over, m/s.
    pub speed_mps: f32,
}

/// What the person sees of the traffic. Asked lazily: only what the rule
/// needs is looked up.
pub trait Traffic {
    /// Seconds before the first vehicle moving at `min_mps` or more
    /// reaches the crossing.
    fn gap_s(&self, min_mps: f32) -> f32;
    /// A driver has stood at the crossing (on one of its lanes) `secs`.
    fn driver_standing(&self, secs: f32) -> bool;
    /// A driver has stood `secs` held by the crossing itself (people on
    /// it), not by a jam beyond it.
    fn driver_held_by_it(&self, secs: f32) -> bool;
}

/// The decision at the kerb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Wait,
    /// Go, lawfully.
    Go,
    /// Go, jaywalking.
    GoAgainst,
}

impl Decision {
    /// `Some(against)` to go, `None` to wait (the shape callers keep).
    pub fn go(self) -> Option<bool> {
        match self {
            Decision::Wait => None,
            Decision::Go => Some(false),
            Decision::GoAgainst => Some(true),
        }
    }
}

/// Seconds of clear road a jaywalker wants before going: the careful want
/// more, someone late less.
pub fn gap_needed(caution: f32, late: bool) -> f32 {
    (3.0 + 4.0 * caution) * if late { 0.75 } else { 1.0 }
}

/// May this person step onto the crossing now? `waited_ticks`: how long
/// they have stood at its kerb; `siren`: lights and sirens coming.
pub fn crossing_decision(control: Control, who: &Crosser, waited_ticks: u64, siren: bool, t: &impl Traffic) -> Decision {
    if siren {
        return Decision::Wait;
    }
    // [r4-hunger] A driver standing at a crossing with no lights for a few
    // ticks is stuck in a jam (the gap still counts every moving vehicle),
    // unless the crossing itself is what holds it.
    let jammed = || waited_ticks >= JAM_WALK_THROUGH_TICKS && !t.driver_held_by_it(GREEN_WAIT_S);
    let go = |ok: bool| if ok { Decision::Go } else { Decision::Wait };
    match control {
        // [r27-crossings] Harvey: "pedestrians need the crossing signal at
        // intersections to cross a street". Never against the light.
        Control::Signal { walk } | Control::Button { walk } if !walk => Decision::Wait,
        Control::Signal { .. } => {
            // [r23-roads] A driver held at the crosswalk itself for
            // `TURN_GAP_WAIT_S` (turning across it) gets a gap.
            if t.driver_held_by_it(TURN_GAP_WAIT_S) {
                return Decision::Wait;
            }
            // With the walk light on, a jam standing or crawling across the
            // crosswalk is walked through (between the cars).
            go(t.gap_s(JAM_CRAWL_MPS) >= LAWFUL_GAP_S)
        }
        Control::Button { .. } => go(t.gap_s(JAM_CRAWL_MPS) >= LAWFUL_GAP_S),
        Control::Zebra => {
            // [w1-roads] A driver kept waiting at a zebra gets to go.
            if !jammed() && t.driver_standing(ZEBRA_PATIENCE_S) {
                return Decision::Wait;
            }
            go(t.gap_s(MOVING_MPS) >= LAWFUL_GAP_S)
        }
        Control::Unmarked { across_m } => {
            // [r2-traffic] Nobody steps out in front of a car standing at
            // it: it is about to go. [r27-walkjam] Unless they have stood
            // here `WALK_STUCK_TICKS` (no way round worth taking): then a
            // lawful gap will do, as at a zebra.
            let stuck = waited_ticks >= WALK_STUCK_TICKS;
            if !stuck && !jammed() && t.driver_standing(GREEN_WAIT_S) {
                return Decision::Wait;
            }
            let gap = t.gap_s(MOVING_MPS);
            if stuck {
                return go(gap >= LAWFUL_GAP_S);
            }
            // Nobody gives way: a gap long enough to get across, plus
            // their margin.
            go(gap >= across_m / who.speed_mps.max(0.5) + gap_needed(who.caution, who.late))
        }
        Control::Jay { lanes } => {
            // [r27-crossings] Only over a quiet street, and [r23-roads]
            // never in front of a driver the spot has held.
            if lanes > JAY_QUIET_LANES || t.driver_held_by_it(ZEBRA_PATIENCE_S) {
                return Decision::Wait;
            }
            if t.gap_s(MOVING_MPS) * who.gap_seen >= gap_needed(who.caution, who.late) {
                Decision::GoAgainst
            } else {
                Decision::Wait
            }
        }
    }
}

/// [r27-crossings] Must a driver in a lane give way to this person? The
/// lane passes over the crossing at `lane_mid` heading `lane_dir` (unit);
/// the crossing is `depth_half` metres deep either side of that point
/// along the lane. The person is at `at` and `step` is the way they still
/// have to go over (`World::feet_end` passes the rest of their way across:
/// held only a tick or two ahead of their pace, drivers met people stepping
/// in too late to stop, and on the big city near misses went from 10 to
/// 210 and people hit from 0 to 25 in two days; a car covers 40-50 m a
/// tick and needs about 20 m to stop). Yes while they are in the lane, or stepping into it within
/// the tick; no once they are clear of it (gone on across, or off down the
/// street), and never for someone elsewhere on the crossing.
pub fn person_in_lane(lane_mid: Vec2, lane_dir: Vec2, depth_half: f32, at: Vec2, step: Vec2) -> bool {
    let rel = at - lane_mid;
    if rel.dot(lane_dir).abs() > depth_half + STRIP_SLACK_M {
        return false;
    }
    let across = Vec2::new(-lane_dir.y, lane_dir.x);
    let off = rel.dot(across);
    let edge = LANE_HALF_M + BODY_HALF_M;
    if off.abs() <= edge {
        return true;
    }
    let toward = -step.dot(across) * off.signum();
    toward > 0.0 && off.abs() - edge <= toward
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Traffic as a table: the gap, and the drivers standing so long.
    struct Seen {
        gap: f32,
        crawl_gap: f32,
        standing: f32,
        held: f32,
    }

    impl Traffic for Seen {
        fn gap_s(&self, min_mps: f32) -> f32 {
            if min_mps >= JAM_CRAWL_MPS {
                self.crawl_gap
            } else {
                self.gap
            }
        }
        fn driver_standing(&self, secs: f32) -> bool {
            self.standing >= secs
        }
        fn driver_held_by_it(&self, secs: f32) -> bool {
            self.held >= secs
        }
    }

    const CLEAR: Seen = Seen { gap: 99.0, crawl_gap: 99.0, standing: 0.0, held: 0.0 };

    fn person() -> Crosser {
        Crosser { caution: 0.3, late: false, gap_seen: 1.0, speed_mps: 1.4 }
    }

    #[test]
    fn nobody_crosses_against_a_light_however_clear() {
        for c in [Control::Signal { walk: false }, Control::Button { walk: false }] {
            assert_eq!(crossing_decision(c, &person(), 100, false, &CLEAR), Decision::Wait, "{c:?}");
        }
        for c in [Control::Signal { walk: true }, Control::Button { walk: true }] {
            assert_eq!(crossing_decision(c, &person(), 0, false, &CLEAR), Decision::Go, "{c:?}");
        }
    }

    #[test]
    fn sirens_keep_everyone_on_the_kerb() {
        for c in [Control::Signal { walk: true }, Control::Zebra, Control::Unmarked { across_m: 7.0 }, Control::Jay { lanes: 2 }] {
            assert_eq!(crossing_decision(c, &person(), 0, true, &CLEAR), Decision::Wait, "{c:?}");
        }
    }

    #[test]
    fn the_walk_light_is_walked_through_a_crawling_jam_but_not_a_moving_car() {
        let jam = Seen { gap: 0.0, crawl_gap: 99.0, standing: 0.0, held: 0.0 };
        assert_eq!(crossing_decision(Control::Signal { walk: true }, &person(), 0, false, &jam), Decision::Go);
        let car = Seen { gap: 0.5, crawl_gap: 0.5, standing: 0.0, held: 0.0 };
        assert_eq!(crossing_decision(Control::Signal { walk: true }, &person(), 0, false, &car), Decision::Wait);
        // A turning driver the crosswalk has held half a minute gets a gap.
        let turner = Seen { held: TURN_GAP_WAIT_S, ..CLEAR };
        assert_eq!(crossing_decision(Control::Signal { walk: true }, &person(), 0, false, &turner), Decision::Wait);
    }

    #[test]
    fn a_zebra_wants_a_lawful_gap_and_lets_a_kept_driver_go() {
        assert_eq!(crossing_decision(Control::Zebra, &person(), 0, false, &Seen { gap: 1.0, ..CLEAR }), Decision::Wait);
        assert_eq!(crossing_decision(Control::Zebra, &person(), 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::Go);
        let kept = Seen { standing: ZEBRA_PATIENCE_S, held: ZEBRA_PATIENCE_S, ..CLEAR };
        assert_eq!(crossing_decision(Control::Zebra, &person(), 0, false, &kept), Decision::Wait);
        // Standing in a jam beyond the zebra (not held by it): walked through.
        let jam = Seen { standing: 60.0, ..CLEAR };
        assert_eq!(crossing_decision(Control::Zebra, &person(), JAM_WALK_THROUGH_TICKS, false, &jam), Decision::Go);
    }

    #[test]
    fn an_unmarked_crossing_wants_time_to_get_over_until_stuck() {
        let c = Control::Unmarked { across_m: 14.0 };
        let five = Seen { gap: 5.0, ..CLEAR };
        // 14 m at 1.4 m/s is 10 s, plus a margin: 5 s is not enough.
        assert_eq!(crossing_decision(c, &person(), 0, false, &five), Decision::Wait);
        assert_eq!(crossing_decision(c, &person(), 0, false, &Seen { gap: 20.0, ..CLEAR }), Decision::Go);
        // Stood there `WALK_STUCK_TICKS`: a lawful gap will do.
        assert_eq!(crossing_decision(c, &person(), WALK_STUCK_TICKS, false, &five), Decision::Go);
        // A car standing at it is about to go.
        assert_eq!(crossing_decision(c, &person(), 0, false, &Seen { standing: GREEN_WAIT_S, held: GREEN_WAIT_S, ..CLEAR }), Decision::Wait);
        // A rider gets over faster than a walker.
        let rider = Crosser { speed_mps: 4.0, ..person() };
        assert_eq!(crossing_decision(c, &rider, 0, false, &Seen { gap: 8.0, ..CLEAR }), Decision::Go);
        assert_eq!(crossing_decision(c, &person(), 0, false, &Seen { gap: 8.0, ..CLEAR }), Decision::Wait);
    }

    #[test]
    fn jaywalking_only_over_a_quiet_street_in_a_gap_they_like() {
        let gap = Seen { gap: 10.0, ..CLEAR };
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &person(), 0, false, &gap), Decision::GoAgainst);
        assert_eq!(crossing_decision(Control::Jay { lanes: 4 }, &person(), 0, false, &gap), Decision::Wait);
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &person(), 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::Wait);
        // Drink makes a short gap look long enough.
        let drunk = Crosser { gap_seen: 3.0, ..person() };
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &drunk, 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::GoAgainst);
    }

    #[test]
    fn a_driver_gives_way_only_to_someone_in_or_stepping_into_its_lane() {
        // A lane heading +x through the crossing at the origin; across is +y.
        let (mid, dir, half) = (Vec2::ZERO, Vec2::X, 1.8);
        // In the lane.
        assert!(person_in_lane(mid, dir, half, Vec2::new(0.3, 1.0), Vec2::ZERO));
        // Two lanes over, walking away: no.
        assert!(!person_in_lane(mid, dir, half, Vec2::new(0.0, 7.0), Vec2::new(0.0, 5.6)));
        // Two lanes over, walking this way at a walker's tick: stepping in.
        assert!(person_in_lane(mid, dir, half, Vec2::new(0.0, 7.0), Vec2::new(0.0, -5.6)));
        // Standing still on the far side of the crossing: no.
        assert!(!person_in_lane(mid, dir, half, Vec2::new(0.0, -7.0), Vec2::ZERO));
        // Just past the lane, going on across: released.
        assert!(!person_in_lane(mid, dir, half, Vec2::new(0.0, -2.6), Vec2::new(0.0, -5.6)));
        // Flag 20: a rider who rode off down the street, 15 m beyond the
        // crossing and in the lane's line: not on the crossing any more.
        assert!(!person_in_lane(mid, dir, half, Vec2::new(15.0, 0.5), Vec2::new(16.0, 0.0)));
    }
}
