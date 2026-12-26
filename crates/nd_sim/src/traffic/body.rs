//! [r45-apart] Where vehicles lie on the road. A lane lists a vehicle by its
//! front, but a bus or a truck reaches back onto the lanes it came along: over a
//! stop line, across the joints of a street laid in short pieces, into the lane
//! of someone who turns off another way. Whoever comes up behind sees its tail
//! there (`Traffic::tails`), whichever way it went.

use super::*;

/// By lane, the rearmost body that reaches back onto it from a lane further on:
/// how far along the lane its tail is (less than 0 where it lies over all of
/// it), and whose.
pub(super) type Tails = crate::hash::FastMap<LaneId, (f32, CarId)>;

/// The lanes a body is followed back over at most (a semi in a tight curve lies on a dozen).
const LANES_BACK: usize = 16;

impl Car {
    /// Its body, as something to stand clear of.
    pub(crate) fn zone(&self) -> SceneZone {
        let len = self.length();
        SceneZone::new(self.pos - Vec2::from_angle(self.heading) * (len * 0.5), self.heading, len * 0.5, super::hazard::body_width(self) * 0.5)
    }

    /// Onto another way, from the lane it is on or the one beside. The lanes its
    /// body still lies on stay in its route behind it.
    pub(super) fn go_by(&mut self, net: &LaneNetwork, way: Vec<LaneId>) {
        let keep = if way.first() == self.route.get(self.idx) { self.idx } else { self.idx + 1 };
        let (mut k, mut left) = (self.idx, self.length() - self.s);
        while k > 0 && left > 0.0 {
            k -= 1;
            let lane = &net.lanes[self.route[k] as usize];
            if !lane.is_beside(self.route[k + 1]) {
                left -= lane.length;
            }
        }
        let mut route = self.route[k..keep].to_vec();
        self.idx = route.len();
        route.extend(way);
        self.route = route;
    }
}

impl Traffic {
    /// Everyone's tail, looked up anew.
    pub(super) fn find_tails(&mut self) {
        let mut tails = std::mem::take(&mut self.tails);
        tails.clear();
        // (A wreck pushed to the edge of its lane is out of the way with all of it:
        // traffic eases past, `pass_side`.)
        for (id, c) in self.cars.iter().filter(|(_, c)| c.s < c.length() && !c.entering && !c.in_stunt() && !self.is_hazard(c)) {
            let (mut at, mut lane, mut k) = (c.s - c.length(), c.route[c.idx], c.idx);
            for _ in 0..LANES_BACK {
                let Some(back) = self.lane_behind(c, &mut k, lane) else { break };
                lane = back;
                at += self.net.lanes[lane as usize].length;
                let last = tails.entry(lane).or_insert((at, id));
                if at < last.0 {
                    *last = (at, id);
                }
                if at >= 0.0 {
                    break;
                }
            }
        }
        self.tails = tails;
    }

    /// The lane that leads into `lane`, for a vehicle that came along its route
    /// up to step `k` (moved back with it): by the route, or the only one there
    /// is (after a change of lanes, or where the route begins).
    fn lane_behind(&self, c: &Car, k: &mut usize, lane: LaneId) -> Option<LaneId> {
        let prev = &self.net.lanes[lane as usize].prev;
        while *k > 0 {
            *k -= 1;
            let l = c.route[*k];
            if prev.contains(&l) {
                return Some(l);
            }
            if !self.net.lanes[l as usize].is_beside(c.route[*k + 1]) {
                break;
            }
        }
        *k = 0;
        match prev[..] {
            [only] => Some(only),
            _ => None,
        }
    }

    /// The tail that reaches back over `lane` from beyond it, but for `me`'s own.
    pub(super) fn tail_over(&self, lane: LaneId, me: &Car) -> Option<(f32, CarId)> {
        self.tails.get(&lane).copied().filter(|t| self.cars.get(t.1).is_some_and(|c| !std::ptr::eq(c, me)))
    }

    /// Whoever is last on `lane` for `me`, coming up behind: how far along it
    /// their tail is, and who (one of those listed there, or one whose tail
    /// reaches back over it).
    pub(super) fn last_on(&self, lane: LaneId, me: &Car) -> Option<(f32, CarId)> {
        let listed = self.tail_on(lane, me).map(|c| (self.cars[c].s - self.cars[c].length(), c));
        match (listed, self.tail_over(lane, me)) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        }
    }
}
