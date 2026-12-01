//! No river stops in the middle of a plain.
//!
//! With the map guide ([`crate::osm`]) a traced channel is left out where
//! it crosses flat or built-up ground with no seen water and no mapped
//! river. What was traced *above* such a stretch then ended at nothing: a
//! river that stops. A river must end in the sea, a lake, a larger river,
//! the map edge, or (dry climates only) a marked sink. So every left-out
//! stretch that has channel above it is settled here, one of three ways:
//!
//! - **Joined**: the stretch is put back, so the channel above runs on
//!   down its traced course. Only where that invents little: a short
//!   stretch ([`JOIN_SHORT_M`]), one that follows a mapped canal or drain
//!   (the stream really continues there, canalised), or one much shorter
//!   than the channel it connects ([`JOIN_RATIO`], [`JOIN_MAX_M`]).
//! - **Sink** (dry beds only): the wash above ends where the plain begins
//!   and is marked as ending in a sink (it runs out on its fan, as desert
//!   washes do). Only for [`SINK_MIN_M`] or more of wash.
//! - **Dropped**: the channel above is left out too, up to the lake or
//!   the left-out stretch before it, with everything that flowed into it.
//!
//! Long straight guesses across a delta or a fen are never put back by
//! this: they have no traced channel above them, or far less than their
//! own length.
//!
//! Pure bookkeeping on the links (no grids), in a fixed order.

/// What a point of a traced link is, for this step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pt {
    /// Channel that stays.
    Keep,
    /// Left out (the map guide's word).
    Gap,
    /// In a lake or in the sea: a river may end here.
    End,
}

/// One traced link.
#[derive(Clone, Debug)]
pub struct StubLink {
    pub id: u64,
    /// The link it flows into (0: none).
    pub next_down: u64,
    /// Upstream to downstream. After the first sea point every point is
    /// [`Pt::End`].
    pub pts: Vec<Pt>,
    /// The point lies along a mapped canal, drain or ditch.
    pub drain: Vec<bool>,
    /// A dry bed in a dry climate: it may end in a sink.
    pub dry: bool,
}

/// A left-out stretch no longer than this is joined when there is at
/// least [`JOIN_MIN_UP_M`] of channel above it, metres.
pub const JOIN_SHORT_M: f64 = 600.0;
pub const JOIN_MIN_UP_M: f64 = 300.0;
/// A longer one is joined when the channel above it is at least this many
/// times as long, up to [`JOIN_MAX_M`].
pub const JOIN_RATIO: f64 = 2.0;
pub const JOIN_MAX_M: f64 = 1500.0;
/// A stretch of which this share runs along a mapped canal, drain or
/// ditch is joined up to [`JOIN_DRAIN_MAX_M`] when there is at least
/// [`JOIN_DRAIN_MIN_UP_M`] of channel above it.
pub const JOIN_DRAIN_SHARE: f64 = 0.7;
pub const JOIN_DRAIN_MAX_M: f64 = 3000.0;
pub const JOIN_DRAIN_MIN_UP_M: f64 = 500.0;
/// A dry bed ends in a sink only when at least this much of it (with what
/// flows into it) lies above the sink, metres; shorter ones are dropped.
pub const SINK_MIN_M: f64 = 800.0;

/// Is a left-out stretch of `gap_m` joined, with `up_m` of channel above?
pub fn joins(up_m: f64, gap_m: f64, drain_share: f64) -> bool {
    (gap_m <= JOIN_SHORT_M && up_m >= JOIN_MIN_UP_M)
        || (drain_share >= JOIN_DRAIN_SHARE && gap_m <= JOIN_DRAIN_MAX_M && up_m >= JOIN_DRAIN_MIN_UP_M)
        || (gap_m <= JOIN_MAX_M && up_m >= JOIN_RATIO * gap_m)
}

/// What [`resolve`] decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StubPlan {
    /// Per link and point: left out in the end (the stretches not joined,
    /// and the dropped channel above them).
    pub gap: Vec<Vec<bool>>,
    /// Per link and point: the piece of channel that ends at this point
    /// ends in a marked sink.
    pub sink: Vec<Vec<bool>>,
    /// Stretches put back, and their length, metres.
    pub joined: usize,
    pub joined_m: f64,
    /// Dry beds that end in a sink.
    pub sinks: usize,
    /// Stubs dropped (counted where they were cut), and the channel that
    /// went with them, metres.
    pub dropped: usize,
    pub dropped_m: f64,
    /// Left out on the map guide's word and not put back, metres.
    pub left_out_m: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum St {
    Keep,
    Gap,
    End,
    Dropped,
}

/// Settle every left-out stretch that has channel above it. `step_m` is
/// the point spacing.
pub fn resolve(links: &[StubLink], step_m: f64) -> StubPlan {
    let n = links.len();
    let mut by_id: Vec<(u64, usize)> = links.iter().enumerate().map(|(i, l)| (l.id, i)).collect();
    by_id.sort_unstable();
    let down: Vec<Option<usize>> = links.iter().map(|l| by_id.binary_search_by_key(&l.next_down, |e| e.0).ok().map(|k| by_id[k].1).filter(|_| l.next_down != 0)).collect();
    let mut tribs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, d) in down.iter().enumerate() {
        if let Some(d) = *d {
            if d != i {
                tribs[d].push(i);
            }
        }
    }
    // Upstream first.
    let mut waiting: Vec<usize> = tribs.iter().map(Vec::len).collect();
    let mut order: Vec<usize> = (0..n).filter(|&i| waiting[i] == 0).collect();
    let mut q = 0;
    while q < order.len() {
        if let Some(d) = down[order[q]] {
            if d != order[q] {
                waiting[d] -= 1;
                if waiting[d] == 0 {
                    order.push(d);
                }
            }
        }
        q += 1;
    }
    let mut st: Vec<Vec<St>> = links
        .iter()
        .map(|l| {
            l.pts
                .iter()
                .map(|p| match p {
                    Pt::Keep => St::Keep,
                    Pt::Gap => St::Gap,
                    Pt::End => St::End,
                })
                .collect()
        })
        .collect();
    let mut plan = StubPlan { sink: links.iter().map(|l| vec![false; l.pts.len()]).collect(), ..Default::default() };
    // Channel connected above the end of each link, metres.
    let mut out_m = vec![0.0f64; n];
    // The left-out stretch at the head of the link is part of one already joined.
    let mut forced = vec![false; n];
    let head_gap = |st: &[Vec<St>], i: usize| st[i].iter().take_while(|s| **s == St::Gap).count();
    for &i in &order {
        let len = st[i].len();
        let mut up: f64 = tribs[i].iter().map(|&t| out_m[t]).sum();
        let mut m = 0;
        while m < len {
            match st[i][m] {
                St::Keep => {
                    up += step_m;
                    m += 1;
                }
                St::End | St::Dropped => {
                    up = 0.0;
                    m += 1;
                }
                St::Gap => {
                    let s = m;
                    while m < len && st[i][m] == St::Gap {
                        m += 1;
                    }
                    let e = m;
                    let force = forced[i] && s == 0;
                    if up <= 0.0 && !force {
                        continue;
                    }
                    // The whole stretch, also where it runs on into the
                    // links below.
                    let mut gap_m = (e - s) as f64 * step_m;
                    if e == len {
                        let mut c = i;
                        while let Some(d) = down[c].filter(|&d| d != c) {
                            let h = head_gap(&st, d);
                            gap_m += h as f64 * step_m;
                            if h == 0 || h < st[d].len() {
                                break;
                            }
                            c = d;
                        }
                    }
                    let drain = links[i].drain[s..e].iter().filter(|b| **b).count() as f64 / (e - s) as f64;
                    if force || joins(up, gap_m, drain) {
                        st[i][s..e].iter_mut().for_each(|p| *p = St::Keep);
                        plan.joined += !force as usize;
                        plan.joined_m += (e - s) as f64 * step_m;
                        up += (e - s) as f64 * step_m;
                        if e == len {
                            if let Some(d) = down[i].filter(|&d| d != i) {
                                forced[d] = head_gap(&st, d) > 0;
                            }
                        }
                    } else {
                        // Not joined: what is above ends in a sink (dry
                        // beds, long enough) or goes.
                        if s > 0 {
                            if links[i].dry && up >= SINK_MIN_M {
                                plan.sink[i][s] = true;
                                plan.sinks += 1;
                            } else {
                                plan.dropped += 1;
                                plan.dropped_m += drop_up(&mut st, &tribs, i, s) as f64 * step_m;
                            }
                        } else {
                            for &t in &tribs[i] {
                                if out_m[t] <= 0.0 {
                                    continue;
                                }
                                let tl = st[t].len();
                                if links[t].dry && out_m[t] >= SINK_MIN_M && tl > 0 {
                                    plan.sink[t][tl - 1] = true;
                                    plan.sinks += 1;
                                } else {
                                    plan.dropped += 1;
                                    plan.dropped_m += drop_up(&mut st, &tribs, t, tl) as f64 * step_m;
                                }
                            }
                        }
                        up = 0.0;
                    }
                }
            }
        }
        out_m[i] = up;
    }
    plan.left_out_m = st.iter().flatten().filter(|s| **s == St::Gap).count() as f64 * step_m;
    plan.gap = st.iter().map(|l| l.iter().map(|s| matches!(s, St::Gap | St::Dropped)).collect()).collect();
    plan
}

/// Drop the channel above point `end` of link `i`: back to the lake, sea or
/// left-out stretch before it, and on up every link that flows into it.
/// Returns the number of points dropped.
fn drop_up(st: &mut [Vec<St>], tribs: &[Vec<usize>], i: usize, end: usize) -> usize {
    let mut dropped = 0;
    let mut stack = vec![(i, end)];
    while let Some((l, end)) = stack.pop() {
        let mut through = true;
        for m in (0..end).rev() {
            if st[l][m] != St::Keep {
                through = false;
                break;
            }
            st[l][m] = St::Dropped;
            dropped += 1;
        }
        if through {
            for &t in &tribs[l] {
                stack.push((t, st[t].len()));
            }
        }
    }
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 20.0;

    /// A link from a pattern: `k` keep, `g` left out, `d` left out along a
    /// mapped drain, `e` lake or sea.
    fn link(id: u64, next_down: u64, pattern: &str, dry: bool) -> StubLink {
        StubLink {
            id,
            next_down,
            pts: pattern
                .chars()
                .map(|c| match c {
                    'k' => Pt::Keep,
                    'e' => Pt::End,
                    _ => Pt::Gap,
                })
                .collect(),
            drain: pattern.chars().map(|c| c == 'd').collect(),
            dry,
        }
    }

    fn rep(c: char, metres: f64) -> String {
        std::iter::repeat_n(c, (metres / STEP) as usize).collect()
    }

    fn kept(plan: &StubPlan, i: usize) -> usize {
        plan.gap[i].iter().filter(|g| !**g).count()
    }

    /// The test of the whole thing: after the plan, is there a kept point
    /// whose way downstream meets a left-out point before a lake, the sea
    /// or the end of the network, without a sink mark?
    fn stubs_left(links: &[StubLink], plan: &StubPlan) -> usize {
        let mut n = 0;
        for (i, l) in links.iter().enumerate() {
            for m in 0..l.pts.len() {
                if plan.gap[i][m] || l.pts[m] == Pt::End {
                    continue;
                }
                // The next point downstream.
                let next = if m + 1 < l.pts.len() {
                    Some((i, m + 1))
                } else {
                    links.iter().position(|o| o.id == l.next_down && l.next_down != 0).filter(|&d| !links[d].pts.is_empty()).map(|d| (d, 0))
                };
                if let Some((d, k)) = next {
                    let sink = plan.sink[i][m] || plan.sink[d][k];
                    if plan.gap[d][k] && links[d].pts[k] != Pt::End && !sink {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    #[test]
    fn a_short_gap_is_joined() {
        // 1 km of stream, 400 m left out (a town block), 1 km more to the sea.
        let links = [link(1, 0, &format!("{}{}{}e", rep('k', 1000.0), rep('g', 400.0), rep('k', 1000.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.joined, plan.dropped, plan.sinks), (1, 0, 0));
        assert!(plan.gap[0].iter().all(|g| !g));
        assert_eq!(plan.joined_m, 400.0);
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn a_stub_above_a_long_gap_is_dropped_with_its_tributaries() {
        // Two hill streams (600 m and 400 m) meet; 300 m further the
        // plain begins: 5 km left out to the sea. Wet climate: all goes.
        let links = [link(1, 3, &rep('k', 600.0), false), link(2, 3, &rep('k', 400.0), false), link(3, 0, &format!("{}{}e", rep('k', 300.0), rep('g', 5000.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.joined, plan.sinks, plan.dropped), (0, 0, 1));
        assert_eq!(kept(&plan, 0) + kept(&plan, 1), 0, "the tributaries go with the stub");
        assert_eq!(plan.gap[2].iter().filter(|g| **g).count(), plan.gap[2].len() - 1, "only the sea point is not left out");
        assert_eq!(plan.dropped_m, 1300.0);
        assert_eq!(plan.left_out_m, 5000.0);
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn straight_guesses_across_a_delta_do_not_come_back() {
        // The Ebro's rice fields: a 300 m gully off the hill, then 6 km of
        // left-out line along mapped canals; and a line with nothing
        // above it at all.
        let links = [link(1, 0, &format!("{}{}e", rep('k', 300.0), rep('d', 6000.0)), true), link(2, 0, &format!("{}e", rep('g', 4000.0)), true)];
        let plan = resolve(&links, STEP);
        assert_eq!(plan.joined, 0);
        assert_eq!(plan.left_out_m, 10_000.0);
        assert_eq!(kept(&plan, 0) + kept(&plan, 1), 2, "only the two sea points stay");
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn a_stream_that_becomes_a_mapped_drain_is_joined() {
        // 2 km of stream, then 2.4 km along a mapped drain to the sea.
        let links = [link(1, 0, &format!("{}{}{}e", rep('k', 2000.0), rep('d', 2400.0), rep('k', 200.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.joined, plan.dropped), (1, 0));
        // The same without the drain: too long to invent.
        let links = [link(1, 0, &format!("{}{}{}e", rep('k', 2000.0), rep('g', 2400.0), rep('k', 200.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.joined, plan.dropped), (0, 1));
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn a_dry_wash_ends_in_a_marked_sink_a_wet_stream_does_not() {
        let pattern = format!("{}{}e", rep('k', 2000.0), rep('g', 6000.0));
        let dry = [link(1, 0, &pattern, true)];
        let plan = resolve(&dry, STEP);
        assert_eq!((plan.joined, plan.sinks, plan.dropped), (0, 1, 0));
        assert_eq!(kept(&plan, 0), 101, "the wash stays (and the sea point)");
        assert!(plan.sink[0][100], "the piece ending at the first left-out point is the sink");
        assert_eq!(plan.sink[0].iter().filter(|s| **s).count(), 1);
        assert_eq!(stubs_left(&dry, &plan), 0);
        // The same course in a wet climate cannot end there.
        let wet = [link(1, 0, &pattern, false)];
        let plan = resolve(&wet, STEP);
        assert_eq!((plan.sinks, plan.dropped), (0, 1));
        assert_eq!(kept(&plan, 0), 1);
        // A dry wash too short to be worth a sink goes as well.
        let short = [link(1, 0, &format!("{}{}e", rep('k', 500.0), rep('g', 6000.0)), true)];
        let plan = resolve(&short, STEP);
        assert_eq!((plan.sinks, plan.dropped), (0, 1));
    }

    #[test]
    fn washes_meeting_at_a_left_out_link_each_get_their_end() {
        // Two washes meet where the plain begins: the link below starts
        // left out. The long one ends in a sink, the short one goes.
        let links = [link(1, 3, &rep('k', 1500.0), true), link(2, 3, &rep('k', 300.0), true), link(3, 0, &format!("{}e", rep('g', 5000.0)), true)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.sinks, plan.dropped, plan.joined), (1, 1, 0));
        assert!(plan.sink[0][74] && kept(&plan, 0) == 75);
        assert_eq!(kept(&plan, 1), 0);
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn a_lake_protects_what_is_above_it() {
        // Stream, lake, 200 m of outlet, then 5 km left out: the outlet
        // stub goes, the stream above the lake stays.
        let links = [link(1, 0, &format!("{}{}{}{}e", rep('k', 1000.0), rep('e', 200.0), rep('k', 200.0), rep('g', 5000.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!(plan.dropped, 1);
        assert!(plan.gap[0][..60].iter().all(|g| !g), "the stream and the lake stay");
        assert!(plan.gap[0][60..70].iter().all(|g| *g), "the outlet stub is dropped");
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn a_gap_across_a_confluence_is_joined_as_one() {
        // 3 km of river; 200 m left out at its end and 300 m at the head
        // of the link below: one 500 m stretch, joined in both.
        let links = [link(1, 2, &format!("{}{}", rep('k', 3000.0), rep('g', 200.0)), false), link(2, 0, &format!("{}{}e", rep('g', 300.0), rep('k', 2000.0)), false)];
        let plan = resolve(&links, STEP);
        assert_eq!((plan.joined, plan.dropped), (1, 0));
        assert_eq!(plan.joined_m, 500.0);
        assert!(plan.gap.iter().flatten().all(|g| !g));
        assert_eq!(stubs_left(&links, &plan), 0);
    }

    #[test]
    fn no_stub_is_left_in_a_tangle() {
        // A made-up network with gaps of many lengths: whatever is
        // decided, nothing kept may run into a left-out stretch unmarked.
        let mut links = Vec::new();
        let pat = |seed: u64| {
            let mut s = String::new();
            let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            for _ in 0..6 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let len = 100.0 + (x % 37) as f64 * 60.0;
                s.push_str(&rep(['k', 'g', 'k', 'd', 'k', 'e', 'k', 'g'][(x >> 8) as usize % 8], len));
            }
            s
        };
        for id in 1..=40u64 {
            // Each flows into a link with a higher id (a forest).
            let next = if id % 7 == 0 || id == 40 { 0 } else { (id + 1 + id % 3).min(40) };
            links.push(link(id, next, &pat(id), id % 2 == 0));
        }
        let plan = resolve(&links, STEP);
        assert_eq!(stubs_left(&links, &plan), 0);
        assert!(plan.joined > 0 && plan.dropped > 0 && plan.sinks > 0, "{} {} {}", plan.joined, plan.dropped, plan.sinks);
        // The same input gives the same plan.
        assert_eq!(resolve(&links, STEP), plan);
    }
}
