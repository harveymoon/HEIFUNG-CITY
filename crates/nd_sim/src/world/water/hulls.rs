//! [r25-flagsb] (PT30-14, Harvey: "never let any boats overlap ever") Every
//! hull on the water as a rectangle, and the check that no two of them
//! touch: ships (freighters, ferries, car ferries and the old harbour
//! boats), the private, emergency and works boats, and the trawlers.

use super::*;
use crate::boats::BoatId;
use crate::ports::ShipId;

/// Which vessel a hull is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HullId {
    Ship(ShipId),
    Boat(BoatId),
    /// A trawler: its fleet's building and its place in the fleet.
    Trawler(BuildingId, u8),
}

/// One hull: its middle, the way its bow points (unit), its length and beam.
#[derive(Clone, Copy, Debug)]
pub struct Hull {
    pub id: HullId,
    pub at: Vec2,
    pub dir: Vec2,
    pub len: f32,
    pub beam: f32,
    /// Under way this tick (not moored, not standing).
    pub moving: bool,
    /// What it is, for reports ("works barge", "car ferry").
    pub what: &'static str,
}

impl Hull {
    /// The rectangle grown by `pad` metres all round.
    fn half(&self, pad: f32) -> (f32, f32) {
        (self.len * 0.5 + pad, self.beam * 0.5 + pad)
    }

    /// Whether this hull and `o` overlap, each grown by `pad` metres
    /// (separating axes of two rectangles).
    pub fn overlaps(&self, o: &Hull, pad: f32) -> bool {
        let d = o.at - self.at;
        let reach = (self.len + o.len) * 0.5 + (self.beam + o.beam) * 0.5 + 2.0 * pad;
        if d.length_squared() > reach * reach {
            return false;
        }
        let (al, ab) = self.half(pad);
        let (bl, bb) = o.half(pad);
        let (ax, bx) = (self.dir, o.dir);
        let (ay, by) = (ax.perp(), bx.perp());
        for axis in [ax, ay, bx, by] {
            let ra = al * ax.dot(axis).abs() + ab * ay.dot(axis).abs();
            let rb = bl * bx.dot(axis).abs() + bb * by.dot(axis).abs();
            if d.dot(axis).abs() >= ra + rb {
                return false;
            }
        }
        true
    }
}

/// The pairs of `hulls` that overlap (indices, lower first), by a grid so a
/// busy harbour is not every pair against every other.
pub fn overlapping_pairs(hulls: &[Hull], pad: f32) -> Vec<(usize, usize)> {
    const CELL: f32 = 96.0;
    let mut grid: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for (i, h) in hulls.iter().enumerate() {
        let r = h.len * 0.5 + h.beam * 0.5 + pad;
        let (x0, x1) = (((h.at.x - r) / CELL).floor() as i32, ((h.at.x + r) / CELL).floor() as i32);
        let (y0, y1) = (((h.at.y - r) / CELL).floor() as i32, ((h.at.y + r) / CELL).floor() as i32);
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid.entry((x, y)).or_default().push(i);
            }
        }
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for cell in grid.values() {
        for (k, &i) in cell.iter().enumerate() {
            for &j in &cell[k + 1..] {
                if hulls[i].overlaps(&hulls[j], pad) {
                    out.push((i.min(j), i.max(j)));
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl World {
    /// Every hull on the water, at the fraction `f` of the way from last
    /// tick to this one (1.0: now), in a fixed order.
    pub fn hulls(&self, f: f32) -> Vec<Hull> {
        let mut out = Vec::new();
        for (id, s) in &self.ports.ships {
            let (at, dir) = s.drawn(f);
            out.push(Hull { id: HullId::Ship(id), at, dir, len: s.length(), beam: Ship::beam_of(s.kind), moving: (s.s - s.prev_s).abs() > 1e-3, what: s.kind.label() });
        }
        for (id, b) in &self.boats.boats {
            let (at, dir) = b.drawn(f);
            let (len, beam) = b.kind.size();
            out.push(Hull { id: HullId::Boat(id), at, dir, len, beam, moving: b.trip.as_ref().is_some_and(|t| (t.s - t.prev_s).abs() > 1e-3), what: b.kind.label() });
        }
        for (b, fl) in &self.fishing.fleets {
            for (k, t) in fl.boats.iter().enumerate() {
                let (at, dir) = fl.boat_drawn(k, f);
                let (len, beam) = crate::fishing::TRAWLER_SIZE;
                out.push(Hull { id: HullId::Trawler(*b, k as u8), at, dir, len, beam, moving: t.phase.at_sea() && (t.s - t.prev_s).abs() > 1e-3, what: "trawler" });
            }
        }
        out
    }

    /// The hulls that overlap now, sampled at `steps` moments between last
    /// tick and this one (a ferry covers hundreds of metres in a tick):
    /// each pair once, with the hulls as they lay when first found touching.
    pub fn hull_overlaps(&self, steps: usize) -> Vec<(Hull, Hull)> {
        let mut seen: BTreeMap<(HullId, HullId), (Hull, Hull)> = BTreeMap::new();
        for k in 1..=steps.max(1) {
            let hulls = self.hulls(k as f32 / steps.max(1) as f32);
            for (i, j) in overlapping_pairs(&hulls, 0.0) {
                seen.entry((hulls[i].id, hulls[j].id)).or_insert((hulls[i], hulls[j]));
            }
        }
        seen.into_values().collect()
    }
}

/// Room the keep-clear pass leaves round every hull, metres (so two hulls
/// lie at least twice this apart), and the little more it pushes to.
const CLEAR_PAD: f32 = 0.4;
const CLEAR_PUSH: f32 = 0.3;
/// How fast a vessel eases back onto its own line once the water is clear,
/// metres a tick.
const CLEAR_EASE: f32 = 1.5;
/// Rounds of pushing apart in one tick.
const CLEAR_ROUNDS: usize = 24;

/// The moments of a tick the keep-clear pass looks at (1.0: now; past it:
/// where a vessel under way will be, so it starts giving way in time).
const CLEAR_AT: [f32; 10] = [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.5, 2.0];

/// One vessel in the keep-clear pass.
#[derive(Clone)]
struct Body {
    id: HullId,
    /// Where its own path or berth has it at each of `CLEAR_AT` (place and
    /// heading).
    line: [(Vec2, Vec2); 10],
    len: f32,
    beam: f32,
    /// How far it lay off its line last tick, and lies now.
    prev_off: Vec2,
    off: Vec2,
    /// Who gives way: the lighter to the heavier.
    weight: u8,
    /// Lying still (moored, docked, hove to).
    pinned: bool,
    /// A ship easing in to or out of its berth: moored small craft make
    /// room for it, not it for them.
    berthing: bool,
    /// Metres of water it keeps between its middle and the shore.
    shore: f32,
    /// How far it runs this tick.
    run: f32,
}

impl Body {
    fn new(id: HullId, at: impl Fn(f32) -> (Vec2, Vec2), size: (f32, f32), clear: [Vec2; 2], weight: u8, berthing: bool) -> Body {
        let (p0, p1) = (at(0.0).0, at(1.0));
        let mut line = [p1; 10];
        for (k, f) in CLEAR_AT.iter().enumerate() {
            line[k] = if *f <= 1.0 { at(*f) } else { (p1.0 + (p1.0 - p0) * (*f - 1.0), p1.1) };
        }
        Body { id, line, len: size.0, beam: size.1, prev_off: clear[1], off: clear[1], weight, pinned: p0.distance_squared(p1.0) < 1e-4, berthing, shore: 0.0, run: p0.distance(p1.0) }
    }

    /// Where it lies now on its own line.
    fn base(&self) -> Vec2 {
        self.line[7].0
    }

    /// Its hull at moment `k` of `CLEAR_AT`: one lying still is where it
    /// lies now, one under way slides from where it was drawn to there.
    fn hull(&self, k: usize) -> Hull {
        let off = if self.pinned { self.off } else { self.prev_off.lerp(self.off, CLEAR_AT[k].min(1.0)) };
        Hull { id: self.id, at: self.line[k].0 + off, dir: self.line[k].1, len: self.len, beam: self.beam, moving: !self.pinned, what: "" }
    }

    /// Could the two touch this tick at all (a quick look before the real one)?
    fn near(&self, o: &Body, pad: f32) -> bool {
        let reach = (self.len + self.beam + o.len + o.beam) * 0.5 + 2.0 * (self.run + o.run) + (self.off - self.prev_off).length() + (o.off - o.prev_off).length() + 2.0 * pad;
        (self.base() + self.off).distance_squared(o.base() + o.off) < reach * reach
    }

    /// The first moment the two touch (each grown by `pad`).
    fn touch(&self, o: &Body, pad: f32) -> Option<usize> {
        if !self.near(o, pad) {
            return None;
        }
        (0..CLEAR_AT.len()).find(|&k| self.hull(k).overlaps(&o.hull(k), pad))
    }
}

/// The ways to move hull `a` clear of `b` (each grown by `pad`): along each
/// side of each rectangle, shortest first; empty when they are clear.
fn ways_clear(a: &Hull, b: &Hull, pad: f32, more: f32) -> Vec<Vec2> {
    if !a.overlaps(b, pad) {
        return Vec::new();
    }
    let r = a.at - b.at;
    let (al, ab) = a.half(pad);
    let (bl, bb) = b.half(pad);
    let (ax, bx) = (a.dir, b.dir);
    let (ay, by) = (ax.perp(), bx.perp());
    let mut out: Vec<Vec2> = Vec::new();
    for n in [ax, ay, bx, by] {
        let reach = al * ax.dot(n).abs() + ab * ay.dot(n).abs() + bl * bx.dot(n).abs() + bb * by.dot(n).abs() + more;
        let along = r.dot(n);
        out.push(n * (reach - along));
        out.push(-n * (reach + along));
    }
    out.sort_by(|x, y| x.length_squared().total_cmp(&y.length_squared()));
    out
}

impl World {
    /// [r25-flagsb] (PT30-14) Keep every hull clear of every other, moving
    /// or moored: where two would touch, the lighter one (or the one under
    /// way, round one lying still) lies off its own line by as much as it
    /// takes, and eases back when the water is clear. Only where the hulls
    /// are drawn moves (`Ship::drawn`, `Boat::drawn`, `Fleet::boat_drawn`);
    /// their trips, times and loads are untouched, so nothing waits and
    /// nothing is late for it.
    pub(in crate::world) fn keep_hulls_clear(&mut self) {
        let mut bodies: Vec<Body> = Vec::new();
        for (id, s) in &self.ports.ships {
            let total = crate::geom::path_length(&s.path);
            // Coming alongside or casting off.
            let near = |x: f32, q: Option<crate::ports::Quay>| (s.s - x).abs() < q.map_or(crate::ports::BERTH_TURN, |q| q.reach());
            let weight = match s.kind {
                ShipKind::Freighter => 6,
                ShipKind::CarFerry => 5,
                ShipKind::Ferry => 4,
                _ => 2,
            };
            let berthing = s.kind.is_big() && (near(0.0, s.home_quay) || near(s.berth_s, s.quay) || near(total, s.home_quay));
            bodies.push(Body::new(HullId::Ship(id), |f| s.pose_at(s.prev_s + (s.s - s.prev_s) * f), (s.length(), Ship::beam_of(s.kind)), s.clear, weight, berthing));
        }
        for (id, b) in &self.boats.boats {
            let weight = match b.kind {
                crate::boats::BoatKind::WorksBarge => 3,
                crate::boats::BoatKind::Yacht | crate::boats::BoatKind::Fireboat => 2,
                crate::boats::BoatKind::JetSki => 0,
                _ => 1,
            } + u8::from(b.duty.is_some());
            bodies.push(Body::new(HullId::Boat(id), |f| b.pose(f), b.kind.size(), b.clear, weight, false));
        }
        for (b, fl) in &self.fishing.fleets {
            for (k, t) in fl.boats.iter().enumerate() {
                bodies.push(Body::new(HullId::Trawler(*b, k as u8), |f| fl.boat_pose(k, f), crate::fishing::TRAWLER_SIZE, t.clear, 2, false));
            }
        }
        if bodies.len() < 2 {
            return;
        }
        let land = &self.landscape;
        for b in &mut bodies {
            // As much water under it as its own line has, up to its beam.
            b.shore = (-land.water_distance(b.base())).clamp(0.0, b.beam * 0.5 + 1.0);
        }
        let wet = |b: &Body, off: Vec2| {
            let p = b.base() + off;
            land.is_water(p) && -land.water_distance(p) >= b.shore - 0.05
        };
        // Ease back toward its own line where that keeps it clear.
        for i in 0..bodies.len() {
            let was = bodies[i].off;
            let d = was.length();
            if d < 1e-3 {
                bodies[i].off = Vec2::ZERO;
                continue;
            }
            bodies[i].off = if d <= CLEAR_EASE { Vec2::ZERO } else { was * ((d - CLEAR_EASE) / d) };
            let free = bodies.iter().enumerate().all(|(j, o)| j == i || bodies[i].touch(o, CLEAR_PAD + CLEAR_PUSH).is_none());
            if !free {
                bodies[i].off = was;
            }
        }
        for round in 0..CLEAR_ROUNDS {
            let mut any = false;
            for i in 0..bodies.len() {
                for j in i + 1..bodies.len() {
                    if bodies[i].touch(&bodies[j], CLEAR_PAD).is_none() {
                        continue;
                    }
                    any = true;
                    // Who gives way.
                    let (a, b) = (&bodies[i], &bodies[j]);
                    let first = if a.pinned != b.pinned {
                        let (still, mover, s, m) = if a.pinned { (a, b, i, j) } else { (b, a, j, i) };
                        if mover.berthing && mover.weight > still.weight { s } else { m }
                    } else if a.weight != b.weight {
                        if a.weight < b.weight { i } else { j }
                    } else {
                        j
                    };
                    let second = if first == i { j } else { i };
                    // Where the one giving way goes: the nearest place
                    // clear of every hull with water under it (further off
                    // in a crowded dock), the other one if it has none;
                    // failing that the nearest water, and the pass comes
                    // back to whoever it then lies on; and late in the pass,
                    // clear of the other hull comes before the water.
                    let place = |bodies: &[Body], m: usize, o: usize, need_wet: bool, need_free: bool| -> Option<Vec2> {
                        let k = bodies[m].touch(&bodies[o], CLEAR_PAD)?;
                        // (Under way it is only part of the way over to its
                        // new place at that moment: so much the further.)
                        let scale = if bodies[m].pinned { 1.0 } else { 1.0 / CLEAR_AT[k].min(1.0) };
                        let ways = ways_clear(&bodies[m].hull(k), &bodies[o].hull(k), CLEAR_PAD, CLEAR_PUSH);
                        for more in [1.0, 2.0, 3.5] {
                            for w in &ways {
                                let off = bodies[m].off + *w * scale * more;
                                if need_wet && !wet(&bodies[m], off) {
                                    continue;
                                }
                                if need_free {
                                    let mut t = bodies[m].clone();
                                    t.off = off;
                                    if !bodies.iter().enumerate().all(|(j, x)| j == m || t.touch(x, CLEAR_PAD).is_none()) {
                                        continue;
                                    }
                                }
                                return Some(off);
                            }
                            if !need_free {
                                break;
                            }
                        }
                        None
                    };
                    let late = round >= CLEAR_ROUNDS / 2;
                    let tries: [(usize, usize, bool, bool); 6] = [(first, second, true, true), (second, first, true, true), (first, second, true, false), (second, first, true, false), (first, second, false, true), (first, second, false, false)];
                    for (n, (m, o, need_wet, need_free)) in tries.into_iter().enumerate() {
                        if n >= 4 && !late {
                            break;
                        }
                        if let Some(off) = place(&bodies, m, o, need_wet, need_free) {
                            bodies[m].off = off;
                            break;
                        }
                    }
                }
            }
            if !any {
                break;
            }
        }
        if hull_debug() {
            for i in 0..bodies.len() {
                for j in i + 1..bodies.len() {
                    if let Some(k) = bodies[i].touch(&bodies[j], 0.0) {
                        let (a, b) = (&bodies[i], &bodies[j]);
                        eprintln!("tick {}: left touching at {} {:?} pinned {} w{} at {} off {} (was {}) / {:?} pinned {} w{} at {} off {} (was {})", self.clock.tick, CLEAR_AT[k], a.id, a.pinned, a.weight, a.base(), a.off, a.prev_off, b.id, b.pinned, b.weight, b.base(), b.off, b.prev_off);
                    }
                }
            }
        }
        // One lying still slides over to its new place where that is clear
        // all the way; else (home from a trip and turned to its berth, new
        // at a quay on top of another) it is there at once.
        // (Twice: one that goes over at once may now be in the way of
        // another's slide.)
        for _ in 0..2 {
            let drawn: Vec<Body> = bodies
                .iter()
                .map(|b| {
                    let mut d = b.clone();
                    if b.pinned && b.prev_off != b.off {
                        d.pinned = false;
                        d.run = (b.off - b.prev_off).length();
                    }
                    d
                })
                .collect();
            for i in 0..bodies.len() {
                if !bodies[i].pinned || bodies[i].prev_off == bodies[i].off {
                    continue;
                }
                if drawn.iter().enumerate().any(|(j, o)| j != i && drawn[i].touch(o, 0.3).is_some()) {
                    bodies[i].prev_off = bodies[i].off;
                }
            }
        }
        for b in bodies {
            let clear = [b.prev_off, b.off];
            match b.id {
                HullId::Ship(id) => self.ports.ships[id].clear = clear,
                HullId::Boat(id) => self.boats.boats[id].clear = clear,
                HullId::Trawler(f, k) => {
                    if let Some(t) = self.fishing.fleets.get_mut(&f).and_then(|fl| fl.boats.get_mut(k as usize)) {
                        t.clear = clear;
                    }
                }
            }
        }
    }
}

/// `ND_HULL_DEBUG=1`: say which hulls the keep-clear pass left touching.
fn hull_debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ND_HULL_DEBUG").is_some())
}
