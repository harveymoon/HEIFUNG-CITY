//! [r24-routing] Landmarks for the lane route search (ALT: A* with
//! landmark bounds by the triangle inequality), as the walk routes use
//! (`walk/route.rs`).
//!
//! A few lanes spread round the edge of the network are landmarks; every
//! lane keeps its cost from each landmark and its cost to each. For any
//! lane `v` and goal `t`, `cost(v, t) >= cost(L, t) - cost(L, v)` and
//! `>= cost(v, L) - cost(t, L)`: a lower bound on what is left to drive,
//! far tighter than the crow line through a city's blocks and junction
//! waits, so a long search expands little more than the route itself. And
//! where a landmark reaches `v` but not `t` (or `t` reaches it but `v` does
//! not), `v` cannot reach `t` at all: a search for a goal out of reach ends
//! at once instead of combing the whole network up to the cap.
//!
//! The costs are over the steps a search from outside a pocket may take
//! (the turns the arrows permit, no lane of a pocket with no way out), each
//! at its fixed cost alone (the drive and the junction's wait,
//! `Rooms::step`, and a lane change's own cost): what a search adds on top
//! (queues, full rings, tolls, U-turns, roundabout lane choice) is never
//! negative, and what it avoids only removes steps, so the bound never
//! exceeds a real route's cost and the search still finds a cheapest route.
//! A search starting in a pocket goes by the crow line alone. Built with
//! the network's other per-lane caches ([`super::routing`]'s `Rooms`), so
//! once per road edit, junction rule change or change of arrows (the
//! default arrows follow the turning counts, every ten minutes at most), in
//! a few milliseconds (the Dijkstras run on up to four threads; the result
//! does not depend on how many).

use super::*;

/// Landmarks placed (fewer on a small or oddly shaped network).
pub(super) const LANDMARKS: usize = 8;

/// The bound is shrunk by this share and this many cost units, so that
/// rounding in the f32 sums of a long route never lets it overestimate.
const SLACK: f32 = 0.99999;
const SLACK_ABS: f32 = 0.05;

/// No landmarks below this many lanes: the crow line does as well.
const MIN_LANES: usize = 64;

/// Every lane's costs from and to each landmark.
pub(crate) struct Landmarks {
    /// Landmarks kept.
    k: usize,
    /// Per lane, `2 * k` costs: from each landmark, then to each landmark
    /// (`INFINITY` out of reach).
    table: Vec<f32>,
    /// The landmark lanes.
    pub(crate) lanes: Vec<LaneId>,
    /// Milliseconds the build took (for probes).
    pub(crate) build_ms: f32,
    /// The steps reversed: what leads into each lane.
    back: Csr,
}

thread_local! {
    /// Lanes seen by [`Landmarks::reaches_back`], by its search number.
    static SEEN: std::cell::RefCell<(u32, Vec<u32>, Vec<u32>)> = const { std::cell::RefCell::new((0, Vec::new(), Vec::new())) };
}

/// A goal's row of the table, read once per search.
pub(crate) struct GoalRow {
    from: [f32; LANDMARKS],
    to: [f32; LANDMARKS],
    k: usize,
}

impl Landmarks {
    /// Bytes the table and the reversed steps take (for probes).
    pub(crate) fn bytes(&self) -> usize {
        self.table.len() * 4 + self.lanes.len() * 4 + self.back.offs.len() * 4 + self.back.to.len() * 8
    }

    /// Can a search from `start` reach `goal` at all, never entering a lane
    /// of `avoid` nor taking either of `steps`? Looked for backwards from the goal over the steps, up to
    /// `budget` lanes: `Some(false)` when every lane that leads to the goal
    /// was seen and the start was not among them; `None` when the budget
    /// ran out first. (A re-plan round a lane often has the goal behind
    /// it: the forward search then combs every lane it can reach, up to the
    /// cap on a big map, before it gives up.)
    pub(crate) fn reaches_back(&self, start: LaneId, goal: LaneId, avoid: &[LaneId], steps: [Option<(LaneId, LaneId)>; 2], budget: usize) -> Option<bool> {
        let n = self.back.offs.len() - 1;
        if goal as usize >= n || start as usize >= n || avoid.contains(&goal) {
            return None;
        }
        SEEN.with(|cell| {
            let mut guard = cell.borrow_mut();
            let (search, stamp, todo) = &mut *guard;
            if stamp.len() != n {
                stamp.clear();
                stamp.resize(n, 0);
                *search = 0;
            }
            *search = search.wrapping_add(1);
            if *search == 0 {
                stamp.iter_mut().for_each(|x| *x = 0);
                *search = 1;
            }
            let id = *search;
            todo.clear();
            todo.push(goal);
            stamp[goal as usize] = id;
            let mut seen = 1usize;
            while let Some(x) = todo.pop() {
                for e in self.back.edges(x) {
                    let u = self.back.to[e];
                    if steps.contains(&Some((u, x))) {
                        continue;
                    }
                    if u == start {
                        return Some(true);
                    }
                    if stamp[u as usize] == id || avoid.contains(&u) {
                        continue;
                    }
                    stamp[u as usize] = id;
                    seen += 1;
                    if seen > budget {
                        return None;
                    }
                    todo.push(u);
                }
            }
            Some(false)
        })
    }

    pub(crate) fn goal(&self, t: LaneId) -> GoalRow {
        let row = &self.table[t as usize * 2 * self.k..(t as usize + 1) * 2 * self.k];
        let mut g = GoalRow { from: [f32::INFINITY; LANDMARKS], to: [f32::INFINITY; LANDMARKS], k: self.k };
        g.from[..self.k].copy_from_slice(&row[..self.k]);
        g.to[..self.k].copy_from_slice(&row[self.k..]);
        g
    }

    /// A lower bound on the cost from the end of lane `v` to the end of the
    /// goal; `INFINITY` when `v` cannot reach the goal at all.
    #[inline]
    pub(crate) fn bound(&self, v: LaneId, t: &GoalRow) -> f32 {
        let k = t.k;
        let row = &self.table[v as usize * 2 * k..(v as usize + 1) * 2 * k];
        let (from, to) = row.split_at(k);
        let mut b = 0.0f32;
        // (Straight through, no way out early: eight at a time. A cost is
        // infinite where there is no way, so where the landmark reaches v
        // but not the goal, or the goal reaches the landmark but v does
        // not, the difference is infinite too: v cannot reach the goal.)
        for (&lv, &lt) in from.iter().zip(&t.from) {
            let x = if lv < f32::INFINITY { lt - lv } else { 0.0 };
            b = if x > b { x } else { b };
        }
        for (&vl, &tl) in to.iter().zip(&t.to) {
            let x = if tl < f32::INFINITY { vl - tl } else { 0.0 };
            b = if x > b { x } else { b };
        }
        (b * SLACK - SLACK_ABS).max(0.0)
    }

    /// Build over the lanes of `net`: `ahead(u, n)` is the fixed cost of
    /// the step from lane `u` onto `n` (one of `u.next`), `beside(u, n)`
    /// that of a lane change from `u` to `n`; None where a search never
    /// takes the step. Deterministic.
    pub(crate) fn build(net: &LaneNetwork, ahead: impl Fn(LaneId, LaneId) -> Option<f32>, beside: impl Fn(LaneId, LaneId) -> Option<f32>) -> Option<Landmarks> {
        let t0 = std::time::Instant::now();
        let n = net.lanes.len();
        if n < MIN_LANES {
            return None;
        }
        // The step graph, packed (CSR), and its reverse.
        let mut offs = Vec::with_capacity(n + 1);
        let mut to: Vec<u32> = Vec::new();
        let mut w: Vec<f32> = Vec::new();
        offs.push(0u32);
        for (u, lane) in net.lanes.iter().enumerate() {
            let u = u as LaneId;
            for &x in &lane.next {
                if let Some(c) = ((x as usize) < n).then(|| ahead(u, x)).flatten() {
                    to.push(x);
                    w.push(c.max(0.0));
                }
            }
            for x in [lane.left, lane.right].into_iter().flatten() {
                if let Some(c) = ((x as usize) < n).then(|| beside(u, x)).flatten() {
                    to.push(x);
                    w.push(c.max(0.0));
                }
            }
            offs.push(to.len() as u32);
        }
        let fwd = Csr { offs, to, w };
        let bwd = fwd.reversed(n);
        let comp = fwd.largest_scc(&bwd, n);
        if comp.len() < MIN_LANES {
            return None;
        }
        // Spread round the edge of the largest strongly connected part:
        // the lane furthest out in each of eight directions from its
        // middle (ties to the lower lane), each kept once.
        let pos = |l: u32| net.lanes[l as usize].end();
        let mid = comp.iter().fold(Vec2::ZERO, |a, &l| a + pos(l)) / comp.len() as f32;
        let mut lms: Vec<u32> = Vec::new();
        for i in 0..LANDMARKS {
            let a = std::f32::consts::TAU * i as f32 / LANDMARKS as f32;
            let dir = Vec2::new(a.cos(), a.sin());
            let best = comp.iter().copied().max_by(|&x, &y| (pos(x) - mid).dot(dir).total_cmp(&(pos(y) - mid).dot(dir)).then(y.cmp(&x)));
            if let Some(b) = best {
                if !lms.contains(&b) {
                    lms.push(b);
                }
            }
        }
        let k = lms.len();
        // 2k Dijkstras, independent: from each landmark on the steps, to
        // each on the reversed steps.
        let jobs: Vec<(u32, bool)> = lms.iter().flat_map(|&l| [(l, true), (l, false)]).collect();
        let threads = std::thread::available_parallelism().map_or(1, |x| x.get()).clamp(1, 4).min(jobs.len());
        let mut out: Vec<Vec<f64>> = vec![Vec::new(); jobs.len()];
        std::thread::scope(|s| {
            let chunk = jobs.len().div_ceil(threads);
            for (js, os) in jobs.chunks(chunk).zip(out.chunks_mut(chunk)) {
                let (fwd, bwd) = (&fwd, &bwd);
                s.spawn(crate::par::helper(move || {
                    for (&(l, forward), o) in js.iter().zip(os.iter_mut()) {
                        *o = if forward { fwd.costs_from(l, n) } else { bwd.costs_from(l, n) };
                    }
                }));
            }
        });
        let mut table = vec![f32::INFINITY; n * 2 * k];
        for (j, d) in out.iter().enumerate() {
            let (i, forward) = (j / 2, j % 2 == 0);
            let col = if forward { i } else { k + i };
            for (v, &c) in d.iter().enumerate() {
                if c.is_finite() {
                    table[v * 2 * k + col] = c as f32;
                }
            }
        }
        Some(Landmarks { k, table, lanes: lms, build_ms: t0.elapsed().as_secs_f32() * 1000.0, back: bwd })
    }
}

/// A packed graph over lanes.
struct Csr {
    offs: Vec<u32>,
    to: Vec<u32>,
    w: Vec<f32>,
}

#[derive(PartialEq)]
struct Item(f64, u32);
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

impl Csr {
    fn edges(&self, u: u32) -> std::ops::Range<usize> {
        self.offs[u as usize] as usize..self.offs[u as usize + 1] as usize
    }

    fn reversed(&self, n: usize) -> Csr {
        let mut count = vec![0u32; n + 1];
        for &v in &self.to {
            count[v as usize + 1] += 1;
        }
        for i in 0..n {
            count[i + 1] += count[i];
        }
        let offs = count.clone();
        let mut fill = count;
        let mut to = vec![0u32; self.to.len()];
        let mut w = vec![0f32; self.to.len()];
        for u in 0..n as u32 {
            for e in self.edges(u) {
                let v = self.to[e] as usize;
                let at = fill[v] as usize;
                to[at] = u;
                w[at] = self.w[e];
                fill[v] += 1;
            }
        }
        Csr { offs, to, w }
    }

    /// Every lane's cost from `src` (in f64, so the sums are as close as
    /// can be).
    fn costs_from(&self, src: u32, n: usize) -> Vec<f64> {
        let mut dist = vec![f64::INFINITY; n];
        let mut heap = BinaryHeap::new();
        dist[src as usize] = 0.0;
        heap.push(Item(0.0, src));
        while let Some(Item(d, u)) = heap.pop() {
            if d > dist[u as usize] {
                continue;
            }
            for e in self.edges(u) {
                let v = self.to[e] as usize;
                let nd = d + self.w[e] as f64;
                if nd < dist[v] {
                    dist[v] = nd;
                    heap.push(Item(nd, v as u32));
                }
            }
        }
        dist
    }

    /// The lanes of the largest strongly connected part (Kosaraju, without
    /// recursion), in lane order; ties to the part with the lowest lane.
    fn largest_scc(&self, rev: &Csr, n: usize) -> Vec<u32> {
        // Finish order on the forward graph.
        let mut seen = vec![false; n];
        let mut order: Vec<u32> = Vec::with_capacity(n);
        let mut stack: Vec<(u32, usize)> = Vec::new();
        for s in 0..n as u32 {
            if seen[s as usize] {
                continue;
            }
            seen[s as usize] = true;
            stack.push((s, self.offs[s as usize] as usize));
            while let Some(top) = stack.last_mut() {
                let (u, e) = *top;
                if e < self.offs[u as usize + 1] as usize {
                    top.1 += 1;
                    let v = self.to[e];
                    if !seen[v as usize] {
                        seen[v as usize] = true;
                        stack.push((v, self.offs[v as usize] as usize));
                    }
                } else {
                    order.push(u);
                    stack.pop();
                }
            }
        }
        // Parts on the reversed graph, latest finish first.
        let mut comp = vec![u32::MAX; n];
        let mut sizes: Vec<u32> = Vec::new();
        let mut todo: Vec<u32> = Vec::new();
        for &s in order.iter().rev() {
            if comp[s as usize] != u32::MAX {
                continue;
            }
            let c = sizes.len() as u32;
            sizes.push(0);
            comp[s as usize] = c;
            todo.push(s);
            while let Some(u) = todo.pop() {
                sizes[c as usize] += 1;
                for e in rev.edges(u) {
                    let v = rev.to[e];
                    if comp[v as usize] == u32::MAX {
                        comp[v as usize] = c;
                        todo.push(v);
                    }
                }
            }
        }
        let Some(max) = sizes.iter().copied().max() else { return Vec::new() };
        // The largest; among equals the one holding the lowest lane.
        let best = (0..n).map(|l| comp[l]).find(|&c| sizes[c as usize] == max).unwrap_or(0);
        (0..n as u32).filter(|&l| comp[l as usize] == best).collect()
    }
}
