//! [r26-lanepaths] (PT31-24) Lanes where a highway splits or joins.
//!
//! Harvey's flag on DC2 (day 56, the off-ramp at (-130, -843)): every lane
//! of the highway took the off-ramp. A junction's connectors fanned each
//! incoming street's lanes over every lane of each exit, so at a diverge
//! the left lane had its own connector onto the slip road and drivers
//! queued in all three lanes at the gore to squeeze into its one lane,
//! stopping the highway. Real diverges: only the nearside lane (or the
//! lanes an exit lane forms from) may take the slip road, the others go
//! straight on; drivers move over ahead of it, and one who missed it goes
//! on to the next exit (the solid line before a junction already makes
//! them find another way rather than stop: `lane_changes`). Merges mirror
//! it: a slip road joins the highway's nearside lane (or the lanes added
//! for it), never across the through lanes.
//!
//! The plan holds at a node where one street comes in and several go out
//! (a diverge) or several come in and one goes out (a merge), every street
//! one way there and at least one a highway or slip road. Elsewhere the
//! junction's own fan is kept.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// On unless a probe switches it off to measure the old fan (never set by
/// the game).
pub static FLOW_PLANS: AtomicBool = AtomicBool::new(true);

/// One link of a plan: lanes `inc.0..inc.1` of street `from` lead into
/// lanes `out.0..out.1` of street `to`, fanned in order.
#[derive(Clone, Debug)]
struct Link {
    from: SegmentId,
    to: SegmentId,
    inc: (usize, usize),
    out: (usize, usize),
}

/// Which lanes lead into which at a diverge or merge.
#[derive(Clone, Debug)]
pub(super) struct FlowPlan {
    links: Vec<Link>,
}

impl FlowPlan {
    /// Does lane `i` (leftmost 0) of `from` get a connector into lane `j`
    /// of `to`?
    pub(super) fn allows(&self, from: SegmentId, i: usize, to: SegmentId, j: usize) -> bool {
        let Some(l) = self.links.iter().find(|l| l.from == from && l.to == to) else { return false };
        if !(l.inc.0..l.inc.1).contains(&i) || !(l.out.0..l.out.1).contains(&j) {
            return false;
        }
        let (i, n) = (i - l.inc.0, l.inc.1 - l.inc.0);
        let (j, m) = (j - l.out.0, l.out.1 - l.out.0);
        fan(i, n, j, m)
    }
}

/// Lane `i` of `n` fanned over `m` lanes reaches lane `j`.
fn fan(i: usize, n: usize, j: usize, m: usize) -> bool {
    let n = n.max(1);
    let lo = i * m / n;
    let hi = ((i + 1) * m).div_ceil(n).saturating_sub(1).max(lo);
    (lo..=hi).contains(&j)
}

/// One street at the node: its lanes there (leftmost first) and where
/// their middle is and which way they run at the node.
struct Arm {
    seg: SegmentId,
    lanes: usize,
    mid: Vec2,
    dir: Vec2,
    /// How much of a main road it is: a carriageway before a slip road,
    /// a highway before a street, then more lanes before fewer
    /// (`order` picks the main road by it, straightness only breaks ties).
    rank: (bool, bool),
}

fn arms(net: &LaneNetwork, roads: &RoadNetwork, set: &[(LaneId, SegmentId)], incoming: bool) -> Vec<Arm> {
    let mut out: Vec<Arm> = Vec::new();
    for &(l, s) in set {
        let lane = &net.lanes[l as usize];
        let (p, d) = if incoming { (lane.end(), lane.end_dir()) } else { (lane.start(), lane.start_dir()) };
        match out.iter_mut().find(|a| a.seg == s) {
            Some(a) => {
                a.mid += p;
                a.lanes += 1;
            }
            None => {
                let seg = roads.segment(s);
                out.push(Arm { seg: s, lanes: 1, mid: p, dir: d, rank: (!seg.ramp, seg.is_highway()) })
            }
        }
    }
    for a in &mut out {
        a.mid /= a.lanes as f32;
    }
    out
}

/// The plan at a diverge or merge, None at any other junction.
pub(super) fn flow_plan(net: &LaneNetwork, roads: &RoadNetwork, approaches: &[SegmentId], incoming: &[(LaneId, SegmentId)], outgoing: &[(LaneId, SegmentId)]) -> Option<FlowPlan> {
    if !FLOW_PLANS.load(AtomicOrdering::Relaxed) || approaches.len() < 3 || !approaches.iter().any(|&s| roads.segment(s).is_highway() || roads.segment(s).ramp) {
        return None;
    }
    let (ins, outs) = (arms(net, roads, incoming, true), arms(net, roads, outgoing, false));
    // Every street one way here.
    if ins.iter().any(|a| outs.iter().any(|b| b.seg == a.seg)) || ins.is_empty() || outs.is_empty() {
        return None;
    }
    if ins.len() == 1 && outs.len() >= 2 {
        Some(diverge(&ins[0], outs))
    } else if outs.len() == 1 && ins.len() >= 2 {
        Some(merge(ins, &outs[0]))
    } else {
        None
    }
}

/// Order `arms` left to right as seen along `dir` from `at`, and find the
/// main one: not a slip road, then a highway, then the most lanes; only
/// then the straightest. (Review of r26: picked by straightness alone, a
/// three-lane highway curving away from a one-lane slip road that carries
/// straight on lost a through lane to the slip road.)
/// `heading`: +1 for streets leaving (their direction says which side
/// they go off to), -1 for streets arriving (a slip road from the right
/// heads left).
fn order(mut arms: Vec<Arm>, at: Vec2, dir: Vec2, heading: f32) -> (Vec<Arm>, usize) {
    // Right of `dir` is `dir.perp_dot(v) > 0` (`LaneNetwork::rebuild`).
    let side = |a: &Arm| dir.perp_dot(a.mid - at) + heading * 4.0 * dir.perp_dot(a.dir);
    arms.sort_by(|a, b| side(a).total_cmp(&side(b)).then(a.seg.cmp(&b.seg)));
    let bend = |a: &Arm| dir.perp_dot(a.dir).atan2(dir.dot(a.dir)).abs();
    let key = |a: &Arm| (a.rank.0, a.rank.1, a.lanes);
    let main = (0..arms.len()).min_by(|&x, &y| key(&arms[y]).cmp(&key(&arms[x])).then(bend(&arms[x]).total_cmp(&bend(&arms[y])))).unwrap_or(0);
    (arms, main)
}

fn diverge(inc: &Arm, outs: Vec<Arm>) -> FlowPlan {
    let n = inc.lanes;
    let (outs, main) = order(outs, inc.mid, inc.dir, 1.0);
    let left: usize = outs[..main].iter().map(|a| a.lanes).sum();
    let right: usize = outs[main + 1..].iter().map(|a| a.lanes).sum();
    // The lanes going on along the main road: as many as it has (or all
    // there are), and every lane the side exits do not take on their own.
    let c = outs[main].lanes.min(n).max(n.saturating_sub(left + right)).clamp(1, n);
    let o = if left == 0 {
        0
    } else if right == 0 {
        n - c
    } else {
        (n - c) * left / (left + right)
    };
    let mut links = vec![Link { from: inc.seg, to: outs[main].seg, inc: (o, o + c), out: (0, outs[main].lanes) }];
    // Exits to the right take the rightmost lanes (at least one, never all
    // of them while there is more than one), outermost first; to the left
    // the leftmost.
    let mut cursor = n;
    for a in outs[main + 1..].iter().rev() {
        let w = a.lanes.min(n.saturating_sub(1)).max(1).min(cursor.max(1));
        let lo = cursor.saturating_sub(w);
        links.push(Link { from: inc.seg, to: a.seg, inc: (lo, lo + w), out: (0, a.lanes) });
        cursor = lo.max(1);
    }
    let mut cursor = 0;
    for a in outs[..main].iter() {
        let w = a.lanes.min(n.saturating_sub(1)).max(1).min(n - cursor.min(n - 1));
        let hi = (cursor + w).min(n);
        links.push(Link { from: inc.seg, to: a.seg, inc: (hi - w, hi), out: (0, a.lanes) });
        cursor = hi.min(n - 1);
    }
    FlowPlan { links }
}

fn merge(ins: Vec<Arm>, out: &Arm) -> FlowPlan {
    let m = out.lanes;
    // Seen from the joined road, looking back the way it comes from.
    let (ins, main) = order(ins, out.mid, out.dir, -1.0);
    let left: usize = ins[..main].iter().map(|a| a.lanes).sum();
    let right: usize = ins[main + 1..].iter().map(|a| a.lanes).sum();
    let c = ins[main].lanes.min(m).max(1);
    let o = if left == 0 {
        0
    } else if right == 0 {
        m - c
    } else {
        (m - c) * left / (left + right)
    };
    let mut links = Vec::new();
    // Slip roads on the right join the lanes added for them, else the
    // nearside lane; on the left the same, mirrored.
    let mut cursor = m;
    let mut main_hi = o + c;
    for a in ins[main + 1..].iter().rev() {
        let room = cursor.saturating_sub(o + c);
        let w = a.lanes.min(room.max(1)).min(cursor.max(1));
        let lo = cursor.saturating_sub(w);
        links.push(Link { from: a.seg, to: out.seg, inc: (0, a.lanes), out: (lo, lo + w) });
        cursor = lo.max(1);
    }
    main_hi = main_hi.max(cursor.min(m));
    let mut cursor = 0;
    let mut main_lo = o;
    for a in ins[..main].iter() {
        let room = o.saturating_sub(cursor);
        let w = a.lanes.min(room.max(1)).min(m - cursor.min(m - 1));
        let hi = (cursor + w).min(m);
        links.push(Link { from: a.seg, to: out.seg, inc: (0, a.lanes), out: (hi - w, hi) });
        cursor = hi.min(m - 1);
    }
    main_lo = main_lo.min(cursor);
    links.push(Link { from: ins[main].seg, to: out.seg, inc: (0, ins[main].lanes), out: (main_lo, main_hi.max(main_lo + 1)) });
    FlowPlan { links }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(seg: u32, lanes: usize, mid: Vec2, dir: Vec2) -> Arm {
        Arm { seg: SegmentId(seg), lanes, mid, dir, rank: (true, lanes >= 3) }
    }

    fn ramp(seg: u32, lanes: usize, mid: Vec2, dir: Vec2) -> Arm {
        Arm { seg: SegmentId(seg), lanes, mid, dir, rank: (false, false) }
    }

    /// Lanes of `from` reaching street `to`, by lane.
    fn reach(p: &FlowPlan, from: u32, n: usize, to: u32, m: usize) -> Vec<Vec<usize>> {
        (0..n).map(|i| (0..m).filter(|&j| p.allows(SegmentId(from), i, SegmentId(to), j)).collect()).collect()
    }

    #[test]
    fn only_the_nearside_lane_takes_the_off_ramp() {
        // Heading +x; right of +x is +y. Three lanes on, three through and
        // a one-lane ramp off to the right.
        let inc = arm(1, 3, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 3, Vec2::new(10.0, 0.0), Vec2::X), arm(3, 1, Vec2::new(10.0, 6.0), Vec2::new(0.95, 0.3).normalize())]);
        assert_eq!(reach(&p, 1, 3, 3, 1), vec![vec![], vec![], vec![0]], "only the right lane exits");
        assert_eq!(reach(&p, 1, 3, 2, 3), vec![vec![0], vec![1], vec![2]], "every lane goes on");
        // Four lanes: the right lane is the exit lane, the other three go on.
        let inc = arm(1, 4, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 3, Vec2::new(10.0, -1.0), Vec2::X), arm(3, 1, Vec2::new(10.0, 7.0), Vec2::new(0.95, 0.3).normalize())]);
        assert_eq!(reach(&p, 1, 4, 3, 1), vec![vec![], vec![], vec![], vec![0]]);
        assert_eq!(reach(&p, 1, 4, 2, 3), vec![vec![0], vec![1], vec![2], vec![]]);
        // A ramp off to the left: the left lane.
        let inc = arm(1, 3, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 3, Vec2::new(10.0, 0.0), Vec2::X), arm(3, 1, Vec2::new(10.0, -6.0), Vec2::new(0.95, -0.3).normalize())]);
        assert_eq!(reach(&p, 1, 3, 3, 1), vec![vec![0], vec![], vec![]]);
        // One lane: it goes both ways.
        let inc = arm(1, 1, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 1, Vec2::new(10.0, 0.0), Vec2::X), arm(3, 1, Vec2::new(10.0, 6.0), Vec2::new(0.95, 0.3).normalize())]);
        assert_eq!(reach(&p, 1, 1, 3, 1), vec![vec![0]]);
        assert_eq!(reach(&p, 1, 1, 2, 1), vec![vec![0]]);
    }

    #[test]
    fn a_highway_curving_away_from_a_straight_slip_road_stays_the_main_road() {
        // Three lanes heading +x; the highway bends off to the left (-y)
        // while a one-lane slip road carries straight on to the right.
        let inc = arm(1, 3, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 3, Vec2::new(10.0, -2.0), Vec2::new(0.9, -0.43).normalize()), ramp(3, 1, Vec2::new(10.0, 5.0), Vec2::X)]);
        assert_eq!(reach(&p, 1, 3, 2, 3), vec![vec![0], vec![1], vec![2]], "every highway lane goes on along the highway");
        assert_eq!(reach(&p, 1, 3, 3, 1), vec![vec![], vec![], vec![0]], "only the nearside lane takes the slip road");
    }

    #[test]
    fn a_slip_road_ending_on_a_one_way_arterial_joins_its_nearside_lane() {
        // A two-lane one-way arterial heading +x, bending in from the
        // left; the slip road comes in straight from the right. The
        // arterial is the main road although the slip road is straighter.
        let out = arm(9, 2, Vec2::ZERO, Vec2::X);
        let p = merge(vec![arm(1, 2, Vec2::new(-10.0, -4.0), Vec2::new(0.9, 0.43).normalize()), ramp(2, 1, Vec2::new(-10.0, 3.0), Vec2::X)], &out);
        assert_eq!(reach(&p, 1, 2, 9, 2), vec![vec![0], vec![1]], "the arterial keeps both its lanes");
        assert_eq!(reach(&p, 2, 1, 9, 2), vec![vec![1]], "the slip road joins the nearside lane");
        // And the slip road off it, going straight on while the arterial bends.
        let inc = arm(1, 2, Vec2::ZERO, Vec2::X);
        let p = diverge(&inc, vec![arm(2, 2, Vec2::new(10.0, -2.0), Vec2::new(0.9, -0.43).normalize()), ramp(3, 1, Vec2::new(10.0, 4.0), Vec2::X)]);
        assert_eq!(reach(&p, 1, 2, 2, 2), vec![vec![0], vec![1]]);
        assert_eq!(reach(&p, 1, 2, 3, 1), vec![vec![], vec![0]]);
    }

    #[test]
    fn an_on_ramp_joins_the_nearside_lane() {
        let out = arm(9, 3, Vec2::ZERO, Vec2::X);
        // Main road three lanes, a ramp from the right (+y side).
        let p = merge(vec![arm(1, 3, Vec2::new(-10.0, 0.0), Vec2::X), arm(2, 1, Vec2::new(-10.0, 6.0), Vec2::new(0.95, -0.3).normalize())], &out);
        assert_eq!(reach(&p, 2, 1, 9, 3), vec![vec![2]], "the ramp joins the right lane only");
        assert_eq!(reach(&p, 1, 3, 9, 3), vec![vec![0], vec![1], vec![2]]);
        // An added lane: the ramp has it to itself.
        let out = arm(9, 4, Vec2::ZERO, Vec2::X);
        let p = merge(vec![arm(1, 3, Vec2::new(-10.0, -1.0), Vec2::X), arm(2, 1, Vec2::new(-10.0, 7.0), Vec2::new(0.95, -0.3).normalize())], &out);
        assert_eq!(reach(&p, 2, 1, 9, 4), vec![vec![3]]);
        assert_eq!(reach(&p, 1, 3, 9, 4), vec![vec![0], vec![1], vec![2]]);
    }
}
