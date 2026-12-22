//! [r39-people] (PT31-14) Where a hull may go: the one rule for every boat
//! and ship under way. The water routes know land from water and nothing
//! else; here a way over the water is taken around the swimming areas off
//! the beaches, off the piers, and out of water too shallow for the hull.

use super::*;
use crate::geom::project_on_segment;

/// What a hull needs: the least depth of water, its beam, and the room over
/// the water it stands in (its air draft), meters.
#[derive(Clone, Copy, Debug)]
pub struct HullNeeds {
    pub depth: f32,
    pub beam: f32,
    pub air: f32,
}

impl HullNeeds {
    /// [r42-bridges] The clear water it takes past a pier or under a deck:
    /// its beam and `CLEAR_OF` either side.
    pub fn lane(&self) -> f32 {
        self.beam + 2.0 * CLEAR_OF
    }
}

/// The swimming area off a beach: from the waterline out to its buoys
/// (`SWIM_OUT`, where the beach is drawn with them), along the whole lot.
pub const SWIM_OUT: f32 = 30.0;
/// A hull passing a beach stays this much farther out where it can.
const OFF_BEACH: f32 = 70.0;
/// Room between a hull and the buoys, or a pier.
const CLEAR_OF: f32 = 5.0;
/// Near its own berth or landing a hull is among piers and shallows.
const ENDS: f32 = 60.0;
/// A way is looked at this often, and a detour leaves it this far ahead.
const STEP: f32 = 6.0;
const LEAD: f32 = 60.0;
/// Room under a bridge's deck is taken every so far along it at the most,
/// and so often to its widest clear way (an arch comes down in a few meters).
const DECK_STEP: f32 = 12.0;
const DECK_STEPS: f32 = 12.0;
/// The detour's grid: its cells (larger over a long stretch) and how far
/// around the stretch it looks.
const CELL: f32 = 8.0;
const CELLS: f32 = 40_000.0;
const AROUND: f32 = 250.0;
/// What a meter of foul water costs against one of clear: never a wall, so
/// a hull with no clear way takes the shortest foul one.
const FOUL_COST: f32 = 25.0;
/// And a meter close off a beach, outside its buoys.
const CLOSE_COST: f32 = 4.0;
/// [r42-bridges] And one under a deck its mast does not clear: worth going
/// a long way along the bridge to where it does.
const LOW_DECK_COST: f32 = 150.0;

struct SwimArea {
    sea: Vec2,
    along: (f32, f32),
    out: f32,
}

/// [r42-bridges] A bridge high enough for ships in places (a plain girder
/// bridge's piers stand too close together to steer between, and its deck
/// is too low for a ship).
struct Deck {
    /// Its piers and towers: the line across the bridge and half the width.
    footings: Vec<([Vec2; 2], f32)>,
    /// Half its width.
    half: f32,
    /// Its line from bank to bank, and how far it bends off the straight.
    line: Vec<Vec2>,
    bend: f32,
    /// The room under it every `step` meters along.
    step: f32,
    rooms: Vec<f32>,
}

impl Deck {
    /// Is something `width` meters wide and `air` tall with its middle at
    /// `p` under it where it is too low for it?
    fn low(&self, p: Vec2, width: f32, air: f32) -> bool {
        // (A quick look first.)
        let banks = [self.line[0], self.line[self.line.len() - 1]];
        project_on_segment(p, banks[0], banks[1]).1.distance(p) < self.half + self.bend + 1.0
            && crate::geom::distance_to_polyline(p, &self.line) < self.half
            && self.room(crate::plan::arc_of(&self.line, p), width) < air
    }

    /// The least room under it over something `width` meters wide at `s`.
    fn room(&self, s: f32, width: f32) -> f32 {
        let last = self.rooms.len() - 1;
        let from = (((s - width * 0.5) / self.step).floor().max(0.0) as usize).min(last);
        let to = (((s + width * 0.5) / self.step).ceil().max(0.0) as usize).min(last);
        self.rooms[from..=to].iter().copied().fold(f32::INFINITY, f32::min)
    }
}

/// The waters as a hull finds them now.
pub struct Fairways<'a> {
    land: &'a Landscape,
    swim: Vec<SwimArea>,
    /// Piers and jetties: the line and half the width.
    piers: Vec<([Vec2; 2], f32)>,
    decks: Vec<Deck>,
}

impl World {
    pub fn fairways(&self) -> Fairways<'_> {
        let mut swim = Vec::new();
        for b in self.shore.beaches.keys() {
            let Some(lot) = self.building_lot(*b) else { continue };
            let sea = lot.shore.seaward;
            if sea.length_squared() < 0.5 {
                continue;
            }
            let across = sea.perp();
            swim.push(SwimArea { sea, along: crate::geom::extents(&lot.polygon, across), out: crate::geom::extents(&lot.polygon, sea).1 });
        }
        swim.sort_by(|a, b| a.out.total_cmp(&b.out).then(a.along.0.total_cmp(&b.along.0)));
        let mut piers: Vec<([Vec2; 2], f32)> = self.ports.ports.values().map(|p| (p.pier, p.kind.pier().1 * 0.5)).collect();
        piers.extend(self.attractions.piers.values().map(|d| ([d.root, d.tip], d.width.max(d.head) * 0.5)));
        piers.extend(self.shore.jetties.values().map(|j| ([j.root, j.tip], 1.5)));
        let mut decks = Vec::new();
        for b in self.bridges.spans.iter().filter(|b| b.kind != crate::bridges::BridgeKind::Girder) {
            let half = b.crossing.hw + 2.0;
            let supports = b.layout.piers.iter().map(|s| (*s, 2.7)).chain(b.layout.towers.iter().map(|s| (*s, b.layout.tower_footing())));
            let footings = supports.map(|(at, thick)| {
                let (p, d) = b.point(at);
                ([p - d.perp() * half, p + d.perp() * half], thick)
            }).collect();
            // And how much room there is under it, bank to bank.
            let n = (b.len() / DECK_STEP.min(b.layout.widest(b.len()) / DECK_STEPS)).ceil().max(1.0) as usize;
            let step = b.len() / n as f32;
            let rooms = (0..=n).map(|k| self.span_room(b, step * k as f32)).collect();
            let banks = [b.point(0.0).0, b.point(b.len()).0];
            let bend = b.line.iter().map(|p| project_on_segment(*p, banks[0], banks[1]).1.distance(*p)).fold(0.0, f32::max);
            decks.push(Deck { footings, half: b.crossing.hw, line: b.line.clone(), bend, step, rooms });
        }
        Fairways { land: &self.landscape, swim, piers, decks }
    }
}

impl Fairways<'_> {
    /// Is `p` in a swimming area, or within `room` of one?
    pub fn swimmers(&self, p: Vec2, room: f32) -> bool {
        self.swim.iter().any(|s| {
            let (v, u) = (p.dot(s.sea) - s.out, p.dot(s.sea.perp()));
            v > -room - 10.0 && v < SWIM_OUT + room && u > s.along.0 - room && u < s.along.1 + room
        })
    }

    pub fn at_pier(&self, p: Vec2, room: f32) -> bool {
        self.piers.iter().chain(self.decks.iter().flat_map(|d| &d.footings)).any(|([a, b], half)| project_on_segment(p, *a, *b).1.distance(p) < half + room)
    }

    /// [r42-bridges] Is `p` under a deck too low for something `air` meters
    /// tall and `width` wide?
    pub fn low_deck(&self, p: Vec2, width: f32, air: f32) -> bool {
        self.decks.iter().any(|d| d.low(p, width, air))
    }

    pub fn too_shallow(&self, p: Vec2, depth: f32) -> bool {
        p.abs().max_element() < self.land.land_half() && crate::landscape::WATER_LEVEL - self.land.height(p) < depth
    }

    /// No water for `hull` at `p`. `ends`: the berths it sails between,
    /// where piers and shallows are its own business (swimmers and low
    /// decks never).
    pub fn foul(&self, p: Vec2, hull: HullNeeds, ends: &[Vec2]) -> bool {
        let room = hull.lane() * 0.5;
        self.swimmers(p, room) || self.low_deck(p, hull.lane(), hull.air) || (ends.iter().all(|e| e.distance(p) > ENDS) && (self.at_pier(p, room) || self.too_shallow(p, hull.depth)))
    }

    /// [r42-bridges] Does the straight leg from `a` to `b` run into a
    /// bridge: under its deck where that is too low for `hull`, or through
    /// one of its piers or towers?
    pub fn hits_bridge(&self, a: Vec2, b: Vec2, hull: HullNeeds) -> bool {
        let n = (a.distance(b) / STEP).ceil().max(1.0) as usize;
        let room = hull.lane() * 0.5;
        let hits = |d: &Deck, p: Vec2| d.low(p, hull.lane(), hull.air) || d.footings.iter().any(|([a, b], half)| project_on_segment(p, *a, *b).1.distance(p) < half + room);
        self.decks.iter().any(|d| (0..=n).any(|k| hits(d, a.lerp(b, k as f32 / n as f32))))
    }

    /// What a meter of the way costs `hull` at `p`: 1 in clear water.
    fn cost(&self, p: Vec2, hull: HullNeeds, ends: &[Vec2]) -> f32 {
        if self.low_deck(p, hull.beam, hull.air) {
            LOW_DECK_COST
        } else if self.foul(p, hull, ends) {
            FOUL_COST
        } else if ends.iter().all(|e| e.distance(p) > ENDS) && self.swimmers(p, OFF_BEACH) {
            CLOSE_COST
        } else {
            1.0
        }
    }

    /// Clear water for `hull` at `p`, under way.
    pub fn clear(&self, p: Vec2, hull: HullNeeds, ends: &[Vec2]) -> bool {
        self.wet(p) && self.cost(p, hull, ends) == 1.0
    }

    fn wet(&self, p: Vec2) -> bool {
        p.abs().max_element() > self.land.land_half() - 40.0 || self.land.is_water(p)
    }

    fn way_cost(&self, way: &[Vec2], hull: HullNeeds, ends: &[Vec2]) -> f32 {
        way.windows(2)
            .map(|w| {
                let len = w[0].distance(w[1]);
                let n = (len / STEP).ceil().max(1.0) as usize;
                (0..n).map(|k| self.cost(w[0].lerp(w[1], (k as f32 + 0.5) / n as f32), hull, ends)).sum::<f32>() * len / n as f32
            })
            .sum()
    }

    /// `route` with every stretch through foul water, or close off a beach, taken around it, as
    /// far as there is water to go around in. A route in clear water comes
    /// back as it was.
    pub fn keep(&self, route: &[Vec2], hull: HullNeeds) -> Vec<Vec2> {
        let (Some(&first), Some(&last)) = (route.first(), route.last()) else { return route.to_vec() };
        let ends = [first, last];
        let total = crate::geom::path_length(route);
        let n = (total / STEP).ceil().max(1.0) as usize;
        let at = |s: f32| crate::geom::point_along(route, s).0;
        let mut stretches: Vec<(f32, f32)> = Vec::new();
        for k in 0..=n {
            let s = total * k as f32 / n as f32;
            if self.cost(at(s), hull, &ends) == 1.0 {
                continue;
            }
            let (lo, hi) = ((s - LEAD).max(0.0), (s + LEAD).min(total));
            match stretches.last_mut() {
                Some(x) if lo <= x.1 => x.1 = hi,
                _ => stretches.push((lo, hi)),
            }
        }
        if stretches.is_empty() {
            return route.to_vec();
        }
        // The corners of the route and how far along they lie.
        let mut along = 0.0;
        let mut corners = vec![(0.0, first)];
        for w in route.windows(2) {
            along += w[0].distance(w[1]);
            corners.push((along, w[1]));
        }
        let mut out: Vec<Vec2> = Vec::new();
        let mut from = -1.0;
        for (lo, hi) in stretches {
            out.extend(corners.iter().filter(|(s, _)| *s > from && *s < lo).map(|c| c.1));
            let old: Vec<Vec2> = std::iter::once(at(lo)).chain(corners.iter().filter(|(s, _)| *s > lo && *s < hi).map(|c| c.1)).chain([at(hi)]).collect();
            let new = self.around(&old, hull, &ends).filter(|w| self.way_cost(w, hull, &ends) < self.way_cost(&old, hull, &ends));
            out.extend(new.unwrap_or(old));
            from = hi;
        }
        out.extend(corners.iter().filter(|(s, _)| *s > from).map(|c| c.1));
        out.dedup_by(|a, b| a.distance(*b) < 0.5);
        out
    }

    /// The cheapest way between the ends of `old` over a grid of the water
    /// there, pulled taut where it is clear.
    fn around(&self, old: &[Vec2], hull: HullNeeds, ends: &[Vec2]) -> Option<Vec<Vec2>> {
        let (a, b) = (*old.first()?, *old.last()?);
        let (lo, hi) = old.iter().fold((a, a), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let (mut lo, mut hi) = (lo - Vec2::splat(AROUND), hi + Vec2::splat(AROUND));
        // [r42-bridges] As far along a deck too low here as to where it
        // clears the mast.
        let steps: Vec<Vec2> = old.windows(2).flat_map(|w| (0..=(w[0].distance(w[1]) / STEP) as usize).map(|k| w[0] + (w[1] - w[0]).normalize_or_zero() * (k as f32 * STEP))).collect();
        for d in &self.decks {
            let Some(p) = steps.iter().find(|p| d.low(**p, hull.lane(), hull.air)) else { continue };
            let along = (0..d.rooms.len()).map(|k| k as f32 * d.step).filter(|s| d.room(*s, hull.lane()) >= hull.air);
            let open = along.map(|s| crate::geom::point_along(&d.line, s).0).min_by(|a, b| a.distance(*p).total_cmp(&b.distance(*p)));
            if let Some(q) = open {
                (lo, hi) = (lo.min(q - Vec2::splat(LEAD)), hi.max(q + Vec2::splat(LEAD)));
            }
        }
        let size = hi - lo;
        let cell = (size.x * size.y / CELLS).sqrt().max(CELL);
        let (nx, ny) = ((size.x / cell).ceil() as i32, (size.y / cell).ceil() as i32);
        let center = |k: i32| lo + Vec2::new((k % nx) as f32 + 0.5, (k / nx) as f32 + 0.5) * cell;
        let cell_of = |p: Vec2| {
            let c = ((p - lo) / cell).floor();
            (c.x as i32).clamp(0, nx - 1) + (c.y as i32).clamp(0, ny - 1) * nx
        };
        let (start, goal) = (cell_of(a), cell_of(b));
        // What a meter in each cell costs, worked out as it is reached
        // (none on land).
        let mut costs: Vec<Option<Option<f32>>> = vec![None; (nx * ny) as usize];
        let mut cost_of = |k: i32| {
            *costs[k as usize].get_or_insert_with(|| {
                let p = center(k);
                (k == start || k == goal || self.wet(p)).then(|| self.cost(p, hull, ends))
            })
        };
        let mut best = vec![f32::INFINITY; (nx * ny) as usize];
        let mut prev = vec![-1i32; (nx * ny) as usize];
        let mut open = std::collections::BinaryHeap::new();
        // (Whole centimeters, so the order is the same everywhere.)
        let key = |c: f32, k: i32| std::cmp::Reverse((((c + center(k).distance(center(goal))) * 100.0) as u64, k));
        best[start as usize] = 0.0;
        open.push(key(0.0, start));
        while let Some(std::cmp::Reverse((_, k))) = open.pop() {
            if k == goal {
                break;
            }
            let here = cost_of(k)?;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (x, y) = (k % nx + dx, k / nx + dy);
                if x < 0 || y < 0 || x >= nx || y >= ny {
                    continue;
                }
                let m = x + y * nx;
                let Some(there) = cost_of(m) else { continue };
                if dx != 0 && dy != 0 && (cost_of(k + dx).is_none() || cost_of(k + dy * nx).is_none()) {
                    continue;
                }
                let c = best[k as usize] + center(k).distance(center(m)) * (here + there) * 0.5;
                if c < best[m as usize] - 0.01 {
                    best[m as usize] = c;
                    prev[m as usize] = k;
                    open.push(key(c, m));
                }
            }
        }
        if !best[goal as usize].is_finite() {
            return None;
        }
        let mut pts = vec![b];
        let mut k = prev[goal as usize];
        while k >= 0 && k != start {
            pts.push(center(k));
            k = prev[k as usize];
        }
        pts.push(a);
        pts.reverse();
        let clear = |p: Vec2, q: Vec2| {
            let n = (p.distance(q) / 4.0).ceil().max(1.0) as usize;
            (0..=n).all(|i| self.clear(p.lerp(q, i as f32 / n as f32), hull, ends))
        };
        let mut out = vec![a];
        let mut i = 0;
        while i + 1 < pts.len() {
            let j = (i + 2..pts.len()).rev().find(|&j| clear(pts[i], pts[j])).unwrap_or(i + 1);
            out.push(pts[j]);
            i = j;
        }
        Some(out)
    }
}
