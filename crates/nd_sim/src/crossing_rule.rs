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
//! The driver's side (`lane_to_person`, Harvey 2026-12-04: "dont expect
//! cars to stop for you, the streets are dangerous"): on a crosswalk (a
//! zebra, a walk light, a push button) a driver stops for a walker or a
//! rider while that person is in its lane or still has it to cross, and
//! lets go the moment they are clear of it; never for someone who has
//! crossed its lane already or gone off down the street. Off a crosswalk
//! (jaywalking, an unmarked crossing) a driver only brakes, as hard as it
//! can, for someone actually in its lane: not for people at the kerb or
//! about to step out. A jaywalker carries that risk; the player sees it on
//! the "Danger to people" map layer (`World::people_danger`).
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
/// it a gap. [r45-apart] Riders going straight on beside a right turn do too.
pub const TURN_GAP_WAIT_S: f32 = 30.0;
/// A car this many metres before the crossing is the one waiting at it.
pub const ZEBRA_WAIT_REACH_M: f32 = 14.0;
/// [r27-walkjam] Ticks at a crossing without lights before taking it for
/// one that will not open (plan round it once, or step out in a lawful gap).
pub const WALK_STUCK_TICKS: u64 = 10;
/// [r27-crossings] Someone this quick over a crossing (a rider, m/s) needs
/// only a lawful gap at an unmarked crossing, as one stuck at it does:
/// drivers watch an unmarked crossing in use and brake for someone in their
/// lane. With a walker's margin on top, riders crossing a busy roundabout's
/// ring each stood minutes at its kerb and the queue backed round the ring
/// (DC2 (6,554): 45-51k rider-minutes inside it in 2 days, main 10k).
pub const QUICK_CROSSER_MPS: f32 = 3.0;
/// [r27-walkjam] The same at a crossing with walk lights.
pub const WALK_STUCK_SIGNAL_TICKS: u64 = 40;
/// Vehicles slower than this (m/s) are standing, not coming.
pub const MOVING_MPS: f32 = 0.5;
/// [r27-crossings] A jaywalk only over a quiet street: at most this many
/// lanes, both ways together (fix 3: fix 2 allowed four and jaywalks rose;
/// Harvey: "why were people J walking"). Wider streets are crossed at a
/// crossing.
pub const JAY_MAX_LANES: u8 = 2;

/// [r27-crossings] Half the width of a traffic lane, metres.
pub const LANE_HALF_M: f32 = 1.75;
/// [r27-crossings] Half a person's width (or a bike's), metres.
pub const BODY_HALF_M: f32 = 0.45;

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
    /// Seconds before the first vehicle moving (at `MOVING_MPS` or more)
    /// reaches the crossing.
    fn gap_s(&self) -> f32;
    /// A driver has stood at the crossing (on one of its lanes) `secs`.
    fn driver_standing(&self, secs: f32) -> bool;
    /// A driver has stood `secs` held by the crossing itself (people on
    /// it), not by a jam beyond it.
    fn driver_held_by_it(&self, secs: f32) -> bool;
    /// [r40-crossing] The way over runs onto the track of a level crossing
    /// that is shut now (its lights on).
    fn onto_shut_track(&self) -> bool;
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
    // [r40-crossing] (BH40-1) Nobody starts over a street whose far side
    // is a shut level crossing's track: stopped at the edge of its band in
    // the middle of the street, a walker held a lorry on the crossing, the
    // train waited for the lorry and the lorry for the walker, for days.
    // They wait at the kerb for the train, as the drivers do at the line.
    if t.onto_shut_track() {
        return Decision::Wait;
    }
    // [r4-hunger] A driver standing at a crossing with no lights for a few
    // ticks is stuck in a jam (the gap still counts every moving vehicle),
    // unless the crossing itself is what holds it.
    let jammed = || waited_ticks >= JAM_WALK_THROUGH_TICKS && !t.driver_held_by_it(GREEN_WAIT_S);
    // [r39-people] Lights and sirens go first, but one standing in a jam is
    // going nowhere: 500 riders waited three hours for an ambulance stuck in
    // a queue at a crossing.
    if siren && !jammed() {
        return Decision::Wait;
    }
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
            // [r27-crossings] With the walk light on, walkers step out once
            // the cars are stopped (a standing jam over the crosswalk is
            // walked through between the cars), never in front of one still
            // rolling. Fix 2 waited until a car had stood there 20 s, and
            // stands of 15+ minutes at kerbs doubled.
            go(t.gap_s() >= LAWFUL_GAP_S)
        }
        Control::Button { .. } => go(t.gap_s() >= LAWFUL_GAP_S),
        Control::Zebra => {
            // [w1-roads] A driver kept waiting at a zebra gets to go.
            if !jammed() && t.driver_standing(ZEBRA_PATIENCE_S) {
                return Decision::Wait;
            }
            go(t.gap_s() >= LAWFUL_GAP_S)
        }
        Control::Unmarked { across_m } => {
            // [r2-traffic] Nobody steps out in front of a car standing at
            // it: it is about to go. [r27-walkjam] Unless they have stood
            // here `WALK_STUCK_TICKS` (no way round worth taking): then a
            // lawful gap will do, as at a zebra.
            let stuck = waited_ticks >= WALK_STUCK_TICKS || who.speed_mps >= QUICK_CROSSER_MPS;
            if !stuck && !jammed() && t.driver_standing(GREEN_WAIT_S) {
                return Decision::Wait;
            }
            let gap = t.gap_s();
            if stuck {
                return go(gap >= LAWFUL_GAP_S);
            }
            // Nobody gives way: a gap long enough to get across, plus
            // their margin.
            go(gap >= across_m / who.speed_mps.max(0.5) + gap_needed(who.caution, who.late))
        }
        Control::Jay { lanes } => {
            // [r23-roads] Never in front of a driver the spot has held.
            if lanes > JAY_MAX_LANES || t.driver_held_by_it(ZEBRA_PATIENCE_S) {
                return Decision::Wait;
            }
            if t.gap_s() * who.gap_seen >= gap_needed(who.caution, who.late) {
                Decision::GoAgainst
            } else {
                Decision::Wait
            }
        }
    }
}

/// [r27-crossings] How far off a crossing's line (metres) someone still
/// counts as on it: a walker at the kerb of a zebra, a rider wheeling over.
/// Further off they have gone on down the street (flag 20: a car held 18 s
/// by a cyclist who had ridden away).
pub const OFF_CROSSING_M: f32 = 4.0;

/// Where a lane passing over a crossing is to a person on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneToPerson {
    /// They are in it now (a driver over it is a near miss or worse).
    In,
    /// They step into it within `reach_m` (a tick's walk): out in the road,
    /// it is theirs before a driver could see them in it.
    Next,
    /// They still have it to cross on their way over, further on.
    Ahead,
    /// Crossed already, or they are not on the crossing at all.
    Clear,
}

/// [r27-crossings] Where the lane meeting crossing `pa..pb` at `lane_at`
/// is to a person at `at` going over it towards `pb` (`to_b`) or `pa`,
/// who covers `reach_m` metres before the next look.
/// Measured along the crossing's own line, so a lane meeting it at an
/// angle (an angled junction arm, a roundabout's ring) is held as soon as
/// anyone starts over, not when they are almost in it. The first version
/// measured along each lane and dropped anyone more than 2.5 m "along" it,
/// which on a skewed crossing was most of the far lanes: drivers there met
/// people too late to stop (near misses 31 -> 249 and people hit 2 -> 8 in
/// two days on Harvey's DC2).
pub fn lane_to_person(pa: Vec2, pb: Vec2, lane_at: Vec2, at: Vec2, to_b: bool, reach_m: f32) -> LaneToPerson {
    let len = pa.distance(pb);
    if len < 0.1 {
        return LaneToPerson::Clear;
    }
    let u = (pb - pa) / len;
    let rel = at - pa;
    if rel.perp_dot(u).abs() > OFF_CROSSING_M {
        return LaneToPerson::Clear;
    }
    let (up, ul) = (rel.dot(u), (lane_at - pa).dot(u));
    if (ul - up).abs() <= LANE_HALF_M + BODY_HALF_M {
        return LaneToPerson::In;
    }
    if (to_b && ul > up) || (!to_b && ul < up) {
        if (ul - up).abs() <= LANE_HALF_M + BODY_HALF_M + reach_m {
            LaneToPerson::Next
        } else {
            LaneToPerson::Ahead
        }
    } else {
        LaneToPerson::Clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Traffic as a table: the gap, and the drivers standing so long.
    struct Seen {
        gap: f32,
        standing: f32,
        held: f32,
        /// The far side is a shut level crossing's track.
        track: bool,
    }

    impl Traffic for Seen {
        fn gap_s(&self) -> f32 {
            self.gap
        }
        fn driver_standing(&self, secs: f32) -> bool {
            self.standing >= secs
        }
        fn driver_held_by_it(&self, secs: f32) -> bool {
            self.held >= secs
        }
        fn onto_shut_track(&self) -> bool {
            self.track
        }
    }

    const CLEAR: Seen = Seen { gap: 99.0, standing: 0.0, held: 0.0, track: false };

    fn person() -> Crosser {
        Crosser { caution: 0.3, late: false, gap_seen: 1.0, speed_mps: 1.4 }
    }

    /// [r40-crossing] (BH40-1) Whatever the crossing, the gap, the wait or
    /// a siren, nobody steps out towards a shut level crossing's track.
    #[test]
    fn nobody_starts_over_towards_a_shut_level_crossing() {
        let shut = Seen { track: true, ..CLEAR };
        for c in [Control::Signal { walk: true }, Control::Button { walk: true }, Control::Zebra, Control::Unmarked { across_m: 7.0 }, Control::Jay { lanes: 1 }] {
            for waited in [0, JAM_WALK_THROUGH_TICKS, WALK_STUCK_SIGNAL_TICKS * 10] {
                assert_eq!(crossing_decision(c, &person(), waited, false, &shut), Decision::Wait, "{c:?} after {waited} ticks");
                assert_eq!(crossing_decision(c, &Crosser { speed_mps: 5.0, ..person() }, waited, false, &shut), Decision::Wait, "a rider, {c:?}");
            }
            assert_ne!(crossing_decision(c, &person(), WALK_STUCK_SIGNAL_TICKS, false, &CLEAR), Decision::Wait, "{c:?}: open again, they go");
        }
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

    /// [r39-people] One stuck in a jam beyond the crossing stops nobody for
    /// good; one still rolling, or held by the people crossing, does.
    #[test]
    fn a_siren_stuck_in_a_jam_is_walked_past() {
        let jam = Seen { gap: 99.0, standing: 60.0, held: 0.0, track: false };
        for c in [Control::Signal { walk: true }, Control::Zebra, Control::Unmarked { across_m: 7.0 }] {
            assert_eq!(crossing_decision(c, &person(), 0, true, &jam), Decision::Wait, "{c:?}");
            assert_eq!(crossing_decision(c, &person(), JAM_WALK_THROUGH_TICKS, true, &jam), Decision::Go, "{c:?}");
            assert_eq!(crossing_decision(c, &person(), JAM_WALK_THROUGH_TICKS, true, &Seen { gap: 0.5, ..jam }), Decision::Wait, "{c:?}");
            assert_eq!(crossing_decision(c, &person(), JAM_WALK_THROUGH_TICKS, true, &Seen { held: 60.0, ..jam }), Decision::Wait, "{c:?}");
        }
    }

    #[test]
    fn the_walk_light_is_walked_through_stopped_cars_but_not_a_moving_one() {
        // Every car over the crosswalk is stopped: go at once, between them.
        let stopped = Seen { gap: 99.0, standing: 0.0, held: 0.0, track: false };
        for c in [Control::Signal { walk: true }, Control::Button { walk: true }] {
            assert_eq!(crossing_decision(c, &person(), 0, false, &stopped), Decision::Go, "{c:?}");
        }
        // A car still rolling (crawling or just pulling off): wait for it,
        // however long they waited for the light.
        let rolling = Seen { gap: 0.8, standing: 30.0, held: 0.0, track: false };
        assert_eq!(crossing_decision(Control::Signal { walk: true }, &person(), 40, false, &rolling), Decision::Wait);
        let car = Seen { gap: 0.5, standing: 0.0, held: 0.0, track: false };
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
        // On a bike (`QUICK_CROSSER_MPS`): a lawful gap will do, as for
        // one stuck there; not for a walker.
        let ring = Control::Unmarked { across_m: 14.0 };
        let rider = Crosser { speed_mps: 4.5, ..person() };
        assert_eq!(crossing_decision(ring, &rider, 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::Go);
        assert_eq!(crossing_decision(ring, &rider, 0, false, &Seen { gap: 1.0, ..CLEAR }), Decision::Wait);
        assert_eq!(crossing_decision(ring, &person(), 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::Wait);
    }

    #[test]
    fn jaywalkers_cross_only_quiet_streets_in_a_gap_they_like() {
        let gap = Seen { gap: 10.0, ..CLEAR };
        assert_eq!(crossing_decision(Control::Jay { lanes: 1 }, &person(), 0, false, &gap), Decision::GoAgainst);
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &person(), 0, false, &gap), Decision::GoAgainst);
        // Three lanes or more is no quiet street, however clear.
        for lanes in [3, 4, 6] {
            assert_eq!(crossing_decision(Control::Jay { lanes }, &person(), 0, false, &Seen { gap: 99.0, ..CLEAR }), Decision::Wait, "{lanes} lanes");
        }
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &person(), 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::Wait);
        // Drink makes a short gap look long enough.
        let drunk = Crosser { gap_seen: 3.0, ..person() };
        assert_eq!(crossing_decision(Control::Jay { lanes: 2 }, &drunk, 0, false, &Seen { gap: 2.0, ..CLEAR }), Decision::GoAgainst);
    }

    #[test]
    fn a_lane_is_held_from_when_someone_starts_over_until_they_are_past_it() {
        use LaneToPerson::*;
        // A crossing from (0,0) to (0,14): four lanes at y = 1.75, 5.25, 8.75, 12.25.
        let (pa, pb) = (Vec2::ZERO, Vec2::new(0.0, 14.0));
        let lanes = [1.75, 5.25, 8.75, 12.25].map(|y| Vec2::new(0.0, y));
        let at = |p: Vec2, to_b: bool| lanes.map(|l| lane_to_person(pa, pb, l, p, to_b, 3.5));
        // At the kerb about to go: every lane is ahead, the first one in reach.
        assert_eq!(at(Vec2::new(0.0, -0.3), true), [In, Next, Ahead, Ahead]);
        // Half way over: the lanes behind are free.
        assert_eq!(at(Vec2::new(0.0, 7.0), true), [Clear, In, In, Next]);
        // Going the other way, the same spot frees the other side.
        assert_eq!(at(Vec2::new(0.0, 7.0), false), [Next, In, In, Clear]);
        // Past the far kerb: nothing held.
        assert_eq!(at(Vec2::new(0.0, 15.0), true), [Clear; 4]);
        // Flag 20: ridden off down the street, 15 m from the crossing's line.
        assert_eq!(at(Vec2::new(15.0, 7.0), true), [Clear; 4]);
        // The review's case: a skewed lane meeting the crossing far from
        // its own middle point is still ahead of someone starting over.
        let skew = Vec2::new(3.0, 10.0);
        assert_eq!(lane_to_person(pa, pb, skew, Vec2::new(0.0, 0.5), true, 2.0), Ahead);
    }
}
