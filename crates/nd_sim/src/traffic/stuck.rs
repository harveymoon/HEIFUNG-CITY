//! [r33-traffic] (refactor Step 8.4, #38) One stuck ladder per vehicle, on
//! one stall clock.
//!
//! A vehicle standing still counts its stall (`Car::stalled`, traffic
//! seconds since it last moved; a bus at its stop or a lorry unloading does
//! not count). Everything traffic does for a vehicle that stands too long
//! is a rung of one ladder, read off that one clock: it gets less fussy
//! about gaps first (giving way, a roundabout), then drivers let it in, it
//! swaps lanes, it gives up the lane change or goes round a full exit, it
//! pulls out into another gap at the kerb, then the other way, and at last
//! takes any way at all. How long each rung waits is in one table, by what
//! the vehicle is (`StuckRole`): a bus keeps to its line longer.
//!
//! The world's own last resorts (a parking hunt given up, an overdue
//! delivery, the airlift for a stranded vehicle) read their own clocks of
//! the trip, not the stall, and stay with their errands.

use super::*;

/// A step of the ladder, in the order a standing vehicle reaches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rung {
    /// A side-road driver stops waiting for a big gap in the main road.
    GiveWayImpatient,
    /// Leaving a roundabout from an inner lane: a shorter gap will do.
    RingExitImpatient,
    /// Waiting at the kerb or at the end of its lane for a lane change: the
    /// next driver along lets it in.
    LetIn,
    /// Side by side with a car that wants its lane: the two swap.
    Swap,
    /// A car in the junction box this long no longer counts as moving off
    /// (a driver waiting to enter gives way to it no more).
    BoxStanding,
    /// Counts as standing in the wait-for graph (gridlock rings).
    Standing,
    /// At the head of its lane: starts looking for another way (and backs
    /// off from this after each try that leaves it standing).
    Rethink,
    /// Gives up a lane change it cannot make and looks for another way.
    GiveUpLaneChange,
    /// Goes round a crash in the junction ahead.
    GoRoundCrash,
    /// Goes round a full exit, by a modest detour.
    GoRound,
    /// At a roundabout's entry: forces in, and the ring lets it.
    RingEntryImpatient,
    /// At the kerb with its spot covered: pulls out into the nearest gap.
    KerbSlide,
    /// At the kerb, not let in: pulls out the other way.
    KerbTurn,
    /// Takes any way out, however long.
    AnyWay,
    /// [r37-traffic] (audit #68) At the end of a ring lane behind a ring
    /// that does not move: gets off at the arm it is at
    /// (`Traffic::bail_off_ring`).
    RingBail,
    /// [r37-traffic] (audit #68) At the end of a lane leading off the map,
    /// unable to make its route's last lane change: drops it and leaves in
    /// its own lane (`Traffic::drop_dead_end_changes`).
    DeadEndGiveUp,
}

/// What the ladder is read for: who waits longer before giving a way up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StuckRole {
    /// Every vehicle but a bus.
    Vehicle,
    /// A bus keeps to its line: it waits for the lane change and for a
    /// full exit to clear before it goes another way.
    Bus,
}

impl StuckRole {
    pub fn of(car: &Car) -> StuckRole {
        match car.own_role() {
            crate::vehicle::VehicleRole::Bus => StuckRole::Bus,
            _ => StuckRole::Vehicle,
        }
    }
}

/// Traffic seconds standing before each rung, and whether the stall must
/// be past it (`true`) or only at it.
pub fn rung_after(role: StuckRole, rung: Rung) -> (f32, bool) {
    match (rung, role) {
        (Rung::GiveWayImpatient, _) => (45.0, false),
        (Rung::RingExitImpatient, _) => (8.0, true),
        (Rung::LetIn, _) => (15.0, true),
        (Rung::Swap, _) => (8.0, true),
        (Rung::BoxStanding, _) => (60.0, false),
        (Rung::Standing, _) => (60.0, true),
        (Rung::Rethink, _) => (10.0, false),
        (Rung::GoRoundCrash, _) => (40.0, false),
        // [pt-transit] A bus leaves its line only after four minutes.
        (Rung::GiveUpLaneChange | Rung::GoRound, StuckRole::Bus) => (240.0, false),
        (Rung::GiveUpLaneChange, StuckRole::Vehicle) => (10.0, false),
        (Rung::GoRound, StuckRole::Vehicle) => (40.0, false),
        (Rung::RingEntryImpatient, _) => (60.0, false),
        (Rung::KerbSlide, _) => (90.0, true),
        // [r19-jams] An hour of game time at the kerb.
        (Rung::KerbTurn, _) => (240.0, false),
        // [r19-jams] Two game hours.
        (Rung::AnyWay, _) => (480.0, false),
        // [r37-traffic] (#68) Were the ring's and the dead end's own
        // constants (RING_BAIL_AFTER, DEAD_END_GIVE_UP); the same for a bus.
        (Rung::RingBail, _) => (20.0, false),
        (Rung::DeadEndGiveUp, _) => (5.0, false),
    }
}

/// Has a vehicle that has stood `stalled` seconds reached `rung`?
pub fn reached(role: StuckRole, rung: Rung, stalled: f32) -> bool {
    let (after, past) = rung_after(role, rung);
    if past {
        stalled > after
    } else {
        stalled >= after
    }
}

impl Car {
    /// Has this vehicle stood long enough for `rung` of its ladder?
    pub fn stuck_at(&self, rung: Rung) -> bool {
        reached(StuckRole::of(self), rung, self.stalled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ladder climbs: a vehicle gives up a lane change before it goes
    /// round a full exit, slides along the kerb before it turns round, and
    /// takes any way last; a bus holds to its line longer than a car.
    #[test]
    fn the_ladder_is_read_in_order_off_one_clock() {
        for role in [StuckRole::Vehicle, StuckRole::Bus] {
            let at = |r| rung_after(role, r).0;
            assert!(at(Rung::Rethink) <= at(Rung::GiveUpLaneChange));
            assert!(at(Rung::GiveUpLaneChange) <= at(Rung::GoRound));
            assert!(at(Rung::LetIn) < at(Rung::KerbSlide) && at(Rung::KerbSlide) < at(Rung::KerbTurn));
            assert!(at(Rung::GoRound) <= at(Rung::KerbTurn) && at(Rung::KerbTurn) < at(Rung::AnyWay));
        }
        assert!(rung_after(StuckRole::Bus, Rung::GoRound).0 > rung_after(StuckRole::Vehicle, Rung::GoRound).0);
        // [r37-traffic] (#68) The ring bail-out and the dead-end give-up
        // are rungs too: a ring car gets off before the driver behind lets
        // anyone in; a dead end's lane change goes before a rethink.
        for role in [StuckRole::Vehicle, StuckRole::Bus] {
            let at = |r| rung_after(role, r).0;
            assert!(at(Rung::DeadEndGiveUp) <= at(Rung::Rethink) && at(Rung::RingBail) < at(Rung::GoRound));
        }
        assert!(!reached(StuckRole::Vehicle, Rung::RingBail, 19.9) && reached(StuckRole::Vehicle, Rung::RingBail, 20.0));
        // At a rung or only past it, as each was always read.
        assert!(reached(StuckRole::Vehicle, Rung::GoRound, 40.0) && !reached(StuckRole::Vehicle, Rung::LetIn, 15.0));
    }
}
