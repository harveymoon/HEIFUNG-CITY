//! [r45-crowd] Room for everyone: who takes up which spot of ground this
//! tick (`Room`), and the shapes of a crowd that stands and waits: around a
//! spot (`knot`), behind a curb (`behind_a_curb`), along a bus stop
//! (`stop_place`), down a ferry pier (`queue_place`), on a station's platform
//! (`along_a_platform`). Which of those places are good ground, and who takes
//! which, is `world/standing.rs`.

use crate::citizens::CitizenId;
use crate::Vec2;
use std::sync::OnceLock;

/// Nearest two people who stand wait beside each other, middle to middle,
/// meters.
pub const STAND_SPACE: f32 = 0.5;
/// Meters between two places in a knot, along a row and between rows: a
/// little more than `STAND_SPACE`, for the shuffle (`shuffled`).
const PLACE_STEP: f32 = 0.62;
const ROW_STEP: f32 = 0.54;
/// Each place is this much off its row at the most: people, not soldiers.
const SHUFFLE: f32 = 0.05;

/// Side of the cells `Room` finds bodies by, meters.
const CELL: f32 = 2.0;
/// Lists the cells share (a power of two).
const LISTS: usize = 1 << 14;
const NONE: u32 = u32::MAX;
/// Bodies further apart in height than this (one up on a footbridge, one in
/// the street under it) are nothing to each other, meters.
const LEVELS_APART: f32 = 2.0;
/// A bike stands on three spots of ground, this far before and behind its
/// middle: 1.8 m long with its rider.
pub const BIKE_REACH: f32 = 0.6;

/// When in the tick: where people are at its end, and half way through it
/// (drawn between two ticks everybody is on the straight line from one end
/// to the other, and two whose lines cross walk through each other there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    End = 0,
    Mid = 1,
}

/// Some bodies of one list: where each is and which it is in `Room::bodies`, and
/// the next group of that list. Of most no more is looked at than where they are,
/// and one line of memory holds that of the whole group. (With each body in a
/// place by itself most of a search was waiting for the memory.)
#[derive(Clone, Copy, Debug)]
#[repr(C, align(64))]
struct Group {
    next: u32,
    len: u32,
    at: [Vec2; GROUP],
    body: [u32; GROUP],
}

const GROUP: usize = 7;

/// What takes up a spot of ground.
#[derive(Clone, Copy, Debug)]
struct Body {
    level: f32,
    /// Standing there (and staying), not passing.
    stands: bool,
    /// A bike where the tick found it, its rider still to ride: in the way of
    /// the bikes that ride before it only.
    yet: bool,
    /// Somebody on foot, or the middle of a bike.
    middle: bool,
    /// `NOBODY` once they have left it.
    who: u64,
}

const NOBODY: u64 = u64::MAX;

/// Everybody outdoors whose place this tick is settled: those who stand,
/// from its start, and those who move, once they have. Not saved: filled
/// afresh each tick from where people are (`World::feet_begin`).
#[derive(Clone, Debug, Default)]
pub struct Room {
    lists: [Vec<u32>; 2],
    groups: Vec<Group>,
    bodies: Vec<Body>,
    /// Each citizen's bodies in `bodies`: the first, and how many.
    of: slotmap::SecondaryMap<CitizenId, (u32, u8)>,
}

/// Who a body is: a citizen, or (`visitor`) someone from out of town.
pub fn who(id: CitizenId) -> u64 {
    slotmap::Key::data(&id).as_ffi()
}

pub fn visitor(id: crate::tourism::TouristId) -> u64 {
    slotmap::Key::data(&id).as_ffi() | 1 << 63
}

/// The cell (`side` meters) `p` is in.
fn cell_of(p: Vec2, side: f32) -> (i32, i32) {
    // (A tick asks this a hundred thousand times: `f32::floor` is a call.)
    let floor = |v: f32| v as i32 - ((v as i32 as f32) > v) as i32;
    (floor(p.x / side), floor(p.y / side))
}

fn cell(p: Vec2) -> (i32, i32) {
    cell_of(p, CELL)
}

fn list(x: i32, y: i32) -> usize {
    list_of(x, y, LISTS)
}

/// Which of `lists` (a power of two) the things in cell (`x`, `y`) are in.
pub(crate) fn list_of(x: i32, y: i32, lists: usize) -> usize {
    let h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    ((h ^ h >> 15) as usize) & (lists - 1)
}

/// Things by the cells (`M` meters a side) they are in: the first of each
/// cell's list and, with each thing, the next.
#[derive(Clone, Debug)]
pub(crate) struct Lists<T, const M: i32> {
    first: Vec<u32>,
    all: Vec<(T, u32)>,
}

/// Lists the cells of a `Lists` share (a power of two), and how much wider
/// than the box asked for it is looked through, meters.
const THINGS: usize = 1 << 12;
const WIDER: f32 = 2.0;

impl<T, const M: i32> Default for Lists<T, M> {
    fn default() -> Self {
        Lists { first: vec![NONE; THINGS], all: Vec::new() }
    }
}

impl<T, const M: i32> Lists<T, M> {
    pub(crate) fn cell(p: Vec2) -> (i32, i32) {
        cell_of(p, M as f32)
    }

    pub(crate) fn reserve(&mut self, more: usize) {
        self.all.reserve(more);
    }

    pub(crate) fn len(&self) -> usize {
        self.all.len()
    }

    /// Those put in cell `at`, the last one first (and some of other cells).
    pub(crate) fn list(&self, at: (i32, i32)) -> impl Iterator<Item = &T> {
        let it = |k: u32| self.all.get(k as usize);
        std::iter::successors(it(self.first[list_of(at.0, at.1, THINGS)]), move |x| it(x.1)).map(|x| &x.0)
    }

    /// `it` is in cell `at`: its place, for `get`, `get_mut` and `moved`.
    pub(crate) fn put(&mut self, at: (i32, i32), it: T) -> u32 {
        let k = self.all.len() as u32;
        let next = std::mem::replace(&mut self.first[list_of(at.0, at.1, THINGS)], k);
        self.all.push((it, next));
        k
    }

    pub(crate) fn get(&self, k: u32) -> Option<&T> {
        self.all.get(k as usize).map(|x| &x.0)
    }

    pub(crate) fn get_mut(&mut self, k: u32) -> Option<&mut T> {
        self.all.get_mut(k as usize).map(|x| &mut x.0)
    }

    /// The thing at place `k` was at `from` and is at `to` now.
    pub(crate) fn moved(&mut self, k: u32, from: Vec2, to: Vec2) {
        let [from, to] = [from, to].map(Self::cell).map(|(x, y)| list_of(x, y, THINGS));
        if from == to {
            return;
        }
        let next = self.all[k as usize].1;
        let mut before = self.first[from];
        if before == k {
            self.first[from] = next;
        } else {
            while self.all[before as usize].1 != k {
                before = self.all[before as usize].1;
            }
            self.all[before as usize].1 = next;
        }
        self.all[k as usize].1 = std::mem::replace(&mut self.first[to], k);
    }

    /// Is any of those in the cells of the box about `a` and `b`, `WIDER` than
    /// that, one that is `wanted`? (Some others are asked about too, and some
    /// twice.)
    pub(crate) fn any(&self, a: Vec2, b: Vec2, mut wanted: impl FnMut(&T) -> bool) -> bool {
        let ((x0, y0), (x1, y1)) = (Self::cell(a.min(b) - Vec2::splat(WIDER)), Self::cell(a.max(b) + Vec2::splat(WIDER)));
        for x in x0..=x1 {
            for y in y0..=y1 {
                let mut k = self.first[list_of(x, y, THINGS)];
                while let Some((it, next)) = self.all.get(k as usize) {
                    if wanted(it) {
                        return true;
                    }
                    k = *next;
                }
            }
        }
        false
    }

    /// Each of those.
    pub(crate) fn each(&self, a: Vec2, b: Vec2, mut f: impl FnMut(&T)) {
        self.any(a, b, |it| {
            f(it);
            false
        });
    }
}

/// `there` as a bike at `at` pointing `fwd` has it: how far along from its
/// middle and from the nearest of its three spots of ground, and how far aside.
fn from_bike(there: Vec2, at: Vec2, fwd: Vec2) -> (f32, f32, f32) {
    let rel = there - at;
    let along = rel.dot(fwd);
    let spot = if along.abs() < 0.5 * BIKE_REACH { 0.0 } else { BIKE_REACH.copysign(along) };
    (along, along - spot, rel.perp_dot(fwd))
}

impl Room {
    pub fn clear(&mut self) {
        for l in &mut self.lists {
            l.clear();
            l.resize(LISTS, NONE);
        }
        self.groups.clear();
        self.bodies.clear();
        self.of.clear();
    }

    fn push(&mut self, when: When, at: Vec2, body: Body) {
        if self.lists[0].is_empty() {
            self.lists = [vec![NONE; LISTS], vec![NONE; LISTS]];
        }
        let (x, y) = cell(at);
        let head = &mut self.lists[when as usize][list(x, y)];
        if self.groups.get(*head as usize).is_none_or(|g| g.len as usize == GROUP) {
            self.groups.push(Group { next: *head, len: 0, at: [Vec2::ZERO; GROUP], body: [0; GROUP] });
            *head = self.groups.len() as u32 - 1;
        }
        let g = &mut self.groups[*head as usize];
        let k = g.len as usize;
        (g.at[k], g.body[k], g.len) = (at, self.bodies.len() as u32, g.len + 1);
        self.bodies.push(body);
    }

    /// Citizen `id` takes up nothing any more.
    pub fn leave(&mut self, id: CitizenId) {
        if let Some(was) = self.of.remove(id) {
            self.clear_away(was);
        }
    }

    fn clear_away(&mut self, (first, n): (u32, u8)) {
        for b in &mut self.bodies[first as usize..first as usize + n as usize] {
            b.who = NOBODY;
        }
    }

    /// The next `n` bodies are what citizen `id` takes up, and nothing else.
    fn takes(&mut self, id: CitizenId, n: u8) {
        if let Some(was) = self.of.insert(id, (self.bodies.len() as u32, n)) {
            self.clear_away(was);
        }
    }

    /// Citizen `id` stands at `at`.
    pub fn stand(&mut self, id: CitizenId, at: Vec2, level: f32) {
        self.go(id, at, at, level);
    }

    /// Citizen `id` goes from `from` to `to` this tick, on foot.
    pub fn go(&mut self, id: CitizenId, from: Vec2, to: Vec2, level: f32) {
        self.takes(id, 2);
        self.anyone(who(id), from, to, level);
    }

    /// Whoever `who` is goes from `from` to `to` this tick (or stands there).
    pub fn anyone(&mut self, who: u64, from: Vec2, to: Vec2, level: f32) {
        let body = Body { level, stands: from == to, yet: false, middle: true, who };
        self.push(When::End, to, body);
        self.push(When::Mid, (from + to) * 0.5, body);
    }

    /// Citizen `id`'s bike, drawn at `at` and pointing `fwd` at the tick's
    /// end and at `mid`, pointing `mid_fwd`, half way.
    pub fn bike(&mut self, id: CitizenId, at: Vec2, fwd: Vec2, mid: Vec2, mid_fwd: Vec2, level: f32) {
        self.takes(id, 6);
        for k in [-BIKE_REACH, 0.0, BIKE_REACH] {
            let body = Body { level, stands: false, yet: false, middle: k == 0.0, who: who(id) };
            self.push(When::End, at + fwd * k, body);
            self.push(When::Mid, mid + mid_fwd * k, body);
        }
    }

    /// Has citizen `id` a bike (`bike`) in the room yet?
    pub fn bike_stands(&self, id: CitizenId) -> bool {
        self.of.get(id).is_some_and(|b| b.1 == 6)
    }

    /// Citizen `id`'s bike where the tick finds it, on the move: until it has
    /// ridden, no other bike takes its place (it may have to stay there).
    pub fn bike_yet(&mut self, id: CitizenId, at: Vec2, fwd: Vec2, level: f32) {
        self.takes(id, 3);
        for k in [-BIKE_REACH, 0.0, BIKE_REACH] {
            self.push(When::End, at + fwd * k, Body { level, stands: false, yet: true, middle: k == 0.0, who: who(id) });
        }
    }

    /// Every body but `me`'s in the box `lo..hi` at `when` that is `near`: where
    /// it is, the last one to come first.
    fn in_box(&self, when: When, lo: Vec2, hi: Vec2, me: u64, near: impl Fn(Vec2) -> bool, mut f: impl FnMut(Vec2, &Body)) {
        let lists = &self.lists[when as usize];
        if lists.is_empty() {
            return;
        }
        let ((x0, y0), (x1, y1)) = (cell(lo), cell(hi));
        for x in x0..=x1 {
            for y in y0..=y1 {
                let mut k = lists[list(x, y)];
                while let Some(g) = self.groups.get(k as usize) {
                    for i in (0..GROUP.min(g.len as usize)).rev() {
                        // (A list has bodies of other cells too.)
                        if near(g.at[i]) {
                            let b = &self.bodies[g.body[i] as usize];
                            if b.who != me && b.who != NOBODY {
                                f(g.at[i], b);
                            }
                        }
                    }
                    k = g.next;
                }
            }
        }
    }

    /// Every body but `me`'s within `reach` of `p` at `when`: where it is, and
    /// how far off (squared).
    fn each(&self, when: When, p: Vec2, level: f32, me: u64, reach: f32, mut f: impl FnMut(Vec2, &Body, f32)) {
        let (r, off) = (Vec2::splat(reach), |at: Vec2| at.distance_squared(p));
        self.in_box(when, p - r, p + r, me, |at| off(at) < reach * reach, |at, b| {
            if (b.level - level).abs() < LEVELS_APART {
                f(at, b, off(at));
            }
        });
    }

    /// How far the nearest body but `me` is from `p` at `when`: `reach` when
    /// nobody is nearer.
    pub fn clearance(&self, when: When, p: Vec2, level: f32, me: u64, reach: f32) -> f32 {
        let mut best = reach * reach;
        self.each(when, p, level, me, reach, |_, b, d| best = if b.yet { best } else { best.min(d) });
        best.sqrt()
    }

    /// Nobody but `me` stands within `STAND_SPACE` of `p`, or ends the tick
    /// there.
    pub fn free(&self, p: Vec2, level: f32, me: u64) -> bool {
        self.clearance(When::End, p, level, me, STAND_SPACE) >= STAND_SPACE
    }

    /// The same of those who stand only: someone who passes close by moves
    /// nobody from their place.
    pub fn nobody_stands(&self, p: Vec2, level: f32, me: u64) -> bool {
        let mut clear = true;
        self.each(When::End, p, level, me, STAND_SPACE - 0.02, |_, b, _| clear &= !b.stands);
        clear
    }

    /// How far a bike at `at` pointing `fwd` would have to back off from
    /// everybody within `space` of it, meters: 0, there is room for it.
    pub fn bike_back_off(&self, at: Vec2, fwd: Vec2, level: f32, me: u64, space: f32) -> f32 {
        let mut off = 0.0f32;
        self.each(When::End, at, level, me, BIKE_REACH + space, |there, _, _| {
            let (along, near, aside) = from_bike(there, at, fwd);
            let room = space * space - aside * aside;
            if near * near < room {
                off = off.max(BIKE_REACH + room.sqrt() - along);
            }
        });
        off
    }

    /// The others within `reach` of the places `me` looks at (`Among::nearest`).
    pub fn among(&self, me: u64, reach: f32) -> Among<'_> {
        Among { room: self, me, reach, lo: Vec2::INFINITY, hi: Vec2::NEG_INFINITY, others: Vec::new() }
    }

    /// Everybody but `me` within `reach` of `p` at `when`.
    pub fn near(&self, when: When, p: Vec2, level: f32, me: u64, reach: f32, out: &mut Vec<Vec2>) {
        out.clear();
        self.each(when, p, level, me, reach, |at, b, _| {
            if !b.yet {
                out.push(at);
            }
        });
    }
}

/// Who is around the places of a rider's search, looked up once for those near
/// each other: where they are, and at what level, in the box `lo..hi`.
pub struct Among<'a> {
    room: &'a Room,
    me: u64,
    reach: f32,
    lo: Vec2,
    hi: Vec2,
    others: Vec<(Vec2, f32)>,
}

impl Among<'_> {
    /// Among others, with no room for it, how far the middle of a bike at `at`
    /// is from the nearest of theirs (or from somebody on foot) at the tick's
    /// end, or from where one is that has still to ride: `reach` when nobody is
    /// nearer. (By the room beside it every place in a full queue was as good as
    /// the next, and a dozen stood on one point.) The search goes on from there
    /// by `on`, in both places abreast.
    pub fn nearest(&mut self, at: Vec2, level: f32, on: Vec2) -> f32 {
        let r = Vec2::splat(self.reach);
        if (at - r).cmplt(self.lo).any() || (at + r).cmpgt(self.hi).any() {
            let wide = if on == Vec2::ZERO { r } else { r + Vec2::splat(crate::rider_pose::ABREAST) };
            let (lo, hi) = (at.min(at + on) - wide, at.max(at + on) + wide);
            (self.lo, self.hi) = (lo, hi);
            self.others.clear();
            self.room.in_box(When::End, lo, hi, self.me, |p| p.cmpge(lo).all() && p.cmple(hi).all(), |p, b| {
                if b.middle {
                    self.others.push((p, b.level));
                }
            });
        }
        let near = self.others.iter().filter(|o| (o.1 - level).abs() < LEVELS_APART).map(|o| o.0.distance_squared(at));
        near.fold(self.reach * self.reach, f32::min).sqrt()
    }
}

/// `p` a little off its row, the same way every time.
fn shuffled(p: Vec2, k: u64) -> Vec2 {
    let j = |salt: u64| (crate::hash::hash01(k, salt, 0x5AFE) - 0.5) * 2.0 * SHUFFLE;
    p + Vec2::new(j(1), j(2))
}

/// Places around a spot, the nearest first: a loose honeycomb out to 6 m.
pub fn knot() -> &'static [Vec2] {
    static AT: OnceLock<Vec<Vec2>> = OnceLock::new();
    AT.get_or_init(|| honeycomb(0.0, KNOT_REACH))
}

/// The same from there on out to 16 m, for when all of those are taken.
pub fn beyond_the_knot() -> &'static [Vec2] {
    static AT: OnceLock<Vec<Vec2>> = OnceLock::new();
    AT.get_or_init(|| honeycomb(KNOT_REACH, 16.0))
}

/// How far a knot of people goes out, meters.
const KNOT_REACH: f32 = 6.0;

fn honeycomb(from: f32, to: f32) -> Vec<Vec2> {
    let (rows, columns) = ((to / ROW_STEP) as i32, (to / PLACE_STEP) as i32 + 1);
    let place = |j: i32, i: i32| Vec2::new((i as f32 + 0.5 * j.rem_euclid(2) as f32) * PLACE_STEP, j as f32 * ROW_STEP);
    let mut at: Vec<Vec2> = (-rows..=rows).flat_map(|j| (-columns..=columns).map(move |i| place(j, i))).collect();
    at.retain(|p| (from == 0.0 || p.length() > from) && p.length() <= to);
    at.sort_by(|a, b| a.length().total_cmp(&b.length()));
    at.iter().enumerate().map(|(k, p)| shuffled(*p, k as u64)).collect()
}

/// Places for those who wait to step off a curb, from the point of the walk
/// line the crossing starts at: (along the curb, toward the street), meters,
/// in the order they fill. A crowd wider than it is deep, as everyone wants
/// to see the road: rows along the curb, the first a hand's width from it.
pub fn behind_a_curb() -> &'static [Vec2] {
    static AT: OnceLock<Vec<Vec2>> = OnceLock::new();
    AT.get_or_init(|| {
        let front = 0.55 * crate::zoning::SIDEWALK - CURB_CLEAR - SHUFFLE;
        let mut at: Vec<Vec2> = Vec::new();
        for j in 0..14i32 {
            for i in -15..=15i32 {
                at.push(Vec2::new((i as f32 + 0.5 * (j % 2) as f32) * PLACE_STEP, front - j as f32 * ROW_STEP));
            }
        }
        let cost = |p: &Vec2| p.x.abs() + 1.3 * (front - p.y);
        at.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
        at.iter().enumerate().map(|(k, p)| shuffled(*p, k as u64 ^ 0xC0B)).collect()
    })
}

/// Nobody stands nearer the curb than this, meters.
pub const CURB_CLEAR: f32 = 0.3;

/// Places on a platform `len` meters long, for people to spread out over as
/// they come: (along it from its middle, across it from `lo` to `hi`),
/// meters. Rows `ROW_STEP` apart; whoever comes first has most of it to
/// choose from, so they fill it loosely from the middle out, not in ranks.
pub fn along_a_platform(len: f32, lo: f32, hi: f32) -> Vec<Vec2> {
    const STEP: f32 = 0.8;
    let rows = ((hi - lo) / ROW_STEP).floor().max(0.0) as usize;
    let half = ((len * 0.5 - 1.5) / STEP).floor().max(0.0) as i32;
    let mut at: Vec<(f32, Vec2)> = Vec::new();
    for j in 0..=rows {
        for i in -half..=half {
            let p = Vec2::new((i as f32 + 0.5 * (j % 2) as f32) * STEP, lo + j as f32 * ROW_STEP);
            let loose = crate::hash::hash01(i as u64, j as u64, 0x91A7);
            at.push((p.x.abs() * 0.6 + loose * len * 0.5, p));
        }
    }
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    at.iter().enumerate().map(|(k, p)| shuffled(p.1, k as u64 ^ 0x91A7)).collect()
}

/// [r42-transit] The `k`th place at a bus stop: meters back from its pole
/// along the curb, and out from the stop point at the curb (the sidewalk is
/// 1.4 to 4.6 m out). Twelve in two files in front of the shelter's bench,
/// the rest four abreast behind it.
pub fn stop_place(k: usize) -> (f32, f32) {
    const STEP: f32 = 0.66;
    if k < 12 {
        return (0.1 + (k / 2) as f32 * STEP, 1.75 + (k % 2) as f32 * 0.62);
    }
    let k = k - 12;
    (5.0 + (k / 4) as f32 * STEP, 1.8 + (k % 4) as f32 * 0.66)
}

/// [r25-viewdeck] The `i`th place in a ferry pier's queue (after any under
/// the shelter): how far along the pier from its root (m; below zero is
/// back on the land behind it) and how far across from its middle toward
/// the boat's side. Two abreast from `head` back to the root, `per_file`
/// rows a file, then a second double file beside it, as many files as fit
/// across a `width` m deck ([`queue_files`]); past those the queue runs on
/// back off the pier's root onto the forecourt in rows across the same
/// files, so a long wait at a big terminal never stands two on one spot.
pub fn queue_place(i: usize, head: f32, per_file: usize, width: f32) -> (f32, f32) {
    let files = queue_files(width);
    let lane = |file: usize, side: usize| width * 0.5 - 1.33 - file as f32 * 1.4 - if side == 0 { 0.0 } else { 0.62 };
    let on_deck = per_file * 2 * files;
    if i < on_deck {
        let (file, rest) = (i / (per_file * 2), i % (per_file * 2));
        return (head - (rest / 2) as f32 * QUEUE_STEP, lane(file, rest % 2));
    }
    let j = i - on_deck;
    let across = files * 2;
    let (row, slot) = (j / across, j % across);
    (-1.0 - row as f32 * QUEUE_STEP, lane(slot / 2, slot % 2))
}

/// [r25-viewdeck] How many double files of a queue fit across a pier's
/// deck `width` m wide, a meter clear of each edge.
pub fn queue_files(width: f32) -> usize {
    (((width - 2.95) / 1.4).floor() as i64 + 1).max(1) as usize
}

/// [r25-viewdeck] Meters between two people in a queue, front to back.
pub const QUEUE_STEP: f32 = 0.75;

/// How much rather a walker steps aside than falls back than walks close to
/// someone (`Room::way_past`): per meter aside, per meter back, and per
/// meter nearer than they like.
const ASIDE: f32 = 0.5;
const BACK: f32 = 0.9;
const CLOSE: f32 = 4.0;
/// Standing inside someone is worse than any step there is room for.
const INSIDE: f32 = 10.0;
/// Two passing each other half way through a tick come this near.
const PASSING: f32 = 0.5;
/// The steps tried: aside by up to this, back by up to this, meters.
const ASIDE_MAX: f32 = 3.0;
pub(crate) const BACK_MAX: f32 = 3.6;

/// Steps aside and back, the least bother first: (aside, back, cost).
fn steps() -> &'static [(f32, f32, f32)] {
    static AT: OnceLock<Vec<(f32, f32, f32)>> = OnceLock::new();
    AT.get_or_init(|| {
        let mut at = Vec::new();
        for i in -10..=10i32 {
            for j in 0..=8i32 {
                let (aside, back) = (i as f32 * ASIDE_MAX / 10.0, j as f32 * BACK_MAX / 8.0);
                at.push((aside, back, ASIDE * aside.abs() + BACK * back));
            }
        }
        // (Aside to the right first where both are as good: keep right.)
        at.sort_by(|a, b| a.2.total_cmp(&b.2).then(b.0.total_cmp(&a.0)));
        at
    })
}

/// A walker's step this tick, for `Room::way_past`.
#[derive(Clone, Copy, Debug)]
pub struct Stride {
    pub me: u64,
    pub level: f32,
    /// Where they stood at the tick's start.
    pub start: Vec2,
    /// Where on the line of their way they get to, the way they go there,
    /// and how far to its right they would walk.
    pub base: Vec2,
    pub dir: Vec2,
    pub side: f32,
    /// The room there is to the left (-) and right of the line.
    pub room: (f32, f32),
    /// How far back along the line they may fall.
    pub back: f32,
    /// How near they come to anyone, if they can help it.
    pub space: f32,
}

/// Those near a walker, kept between walkers for its room.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    end: Vec<Vec2>,
    mid: Vec<Vec2>,
}

impl Room {
    /// Where a walker ends the tick: at the place wished for when nobody is
    /// near it (nor half way there), else at the one that takes the least
    /// stepping aside, falling back and squeezing past. Their side of the
    /// line there, how far they fell back, and whether it is inside someone
    /// (nowhere else to go).
    pub fn way_past(&self, s: &Stride, beside: &mut Beside) -> (f32, f32, bool) {
        let right = Vec2::new(-s.dir.y, s.dir.x);
        let place = |side: f32, back: f32| s.base + right * side - s.dir * back;
        let wish = place(s.side, 0.0);
        if self.clearance(When::End, wish, s.level, s.me, s.space) >= s.space && self.clearance(When::Mid, (s.start + wish) * 0.5, s.level, s.me, PASSING) >= PASSING {
            return (s.side, 0.0, false);
        }
        // Everyone about the steps that may be tried.
        let (lo, hi) = (s.room.0.min(s.side).max(s.side - ASIDE_MAX), s.room.1.max(s.side).min(s.side + ASIDE_MAX));
        let back = s.back.clamp(0.0, BACK_MAX);
        let middle = place((lo + hi) * 0.5, back * 0.5);
        let reach = ((hi - lo) * 0.5).hypot(back * 0.5);
        self.near(When::End, middle, s.level, s.me, reach + s.space, &mut beside.end);
        self.near(When::Mid, (s.start + middle) * 0.5, s.level, s.me, reach * 0.5 + PASSING, &mut beside.mid);
        let nearest = |v: &[Vec2], p: Vec2, most: f32| v.iter().map(|q| q.distance_squared(p)).fold(most * most, f32::min).sqrt();
        let mut best = (f32::INFINITY, s.side, 0.0, true);
        for &(aside, b, cost) in steps() {
            if cost >= best.0 {
                break;
            }
            let side = s.side + aside;
            if b > back + 1e-3 || (aside != 0.0 && (side < s.room.0 || side > s.room.1)) {
                continue;
            }
            let p = place(side, b);
            let d = nearest(&beside.end, p, s.space);
            let mut c = cost + CLOSE * (s.space - d);
            let inside = d < STAND_SPACE;
            if inside {
                c += INSIDE + 2.0 * INSIDE * (STAND_SPACE - d);
            }
            if c >= best.0 {
                continue;
            }
            let m = nearest(&beside.mid, (s.start + p) * 0.5, PASSING);
            c += 3.0 * (PASSING - m) + if m < 0.4 { CLOSE } else { 0.0 };
            if c < best.0 {
                best = (c, side, b, inside);
            }
        }
        (best.1, best.2, best.3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r25-viewdeck] (review) A long wait at a big terminal (a 380-place
    /// car ferry on a 12 m deck, a 30 m small pier) never stands two
    /// riders on one spot: the files stop at the deck's far edge and the
    /// rest queue back onto the forecourt.
    #[test]
    fn a_long_ferry_queue_never_stacks_people() {
        for (len, width) in [(30.0f32, 6.0f32), (44.0, 12.0)] {
            let head = len - 2.0;
            let per_file = ((head - 1.0) / QUEUE_STEP) as usize;
            let places: Vec<(f32, f32)> = (0..1200).map(|i| queue_place(i, head, per_file, width)).collect();
            for (i, a) in places.iter().enumerate() {
                assert!(a.1.abs() <= width * 0.5 - 0.9, "{i}: {:.2} across a {width} m deck", a.1);
                assert!(a.0 <= head + 0.01, "{i}: past the head");
                for b in &places[..i] {
                    assert!((a.0 - b.0).hypot(a.1 - b.1) >= STAND_SPACE, "{i} on another's spot: {a:?} {b:?}");
                }
            }
            let on_deck = places.iter().filter(|p| p.0 >= 0.0).count();
            assert_eq!(on_deck, per_file * 2 * queue_files(width));
        }
        assert_eq!(queue_files(6.0), 3);
    }

    /// [r42-transit] Riders at a bus stop stand on the sidewalk (1.4 to 4.6 m
    /// out from the stop point), clear of the road and of each other.
    #[test]
    fn a_crowd_at_a_bus_stop_stands_on_the_sidewalk() {
        let places: Vec<(f32, f32)> = (0..90).map(stop_place).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(a.1 > 1.6 && a.1 < 1.4 + crate::zoning::SIDEWALK - 0.4 && a.0 > 0.0 && a.0 < 20.0, "{i}: {a:?}");
            assert!(places[..i].iter().all(|b| (a.0 - b.0).hypot(a.1 - b.1) >= STAND_SPACE), "{i} on another's spot: {a:?}");
        }
    }

    /// Every shape a crowd takes keeps its people half a meter apart, and
    /// the crowd at a curb a hand's width off it.
    #[test]
    fn no_two_places_of_a_crowd_are_on_one_spot() {
        let apart = |name: &str, v: &[Vec2]| {
            for (i, a) in v.iter().enumerate() {
                assert!(v[..i].iter().all(|b| a.distance(*b) >= STAND_SPACE), "{name} {i}: {a:?}");
            }
        };
        apart("knot", knot());
        apart("curb", behind_a_curb());
        apart("platform", &along_a_platform(60.0, -1.2, 1.0));
        assert!(knot()[0].length() < 0.1 && knot().len() > 250);
        let curb = 0.55 * crate::zoning::SIDEWALK - CURB_CLEAR;
        assert!(behind_a_curb().iter().all(|p| p.y <= curb + 1e-3));
        // The first of them right at the crossing, the next beside them.
        assert!(behind_a_curb()[..5].iter().all(|p| p.x.abs() < 1.5 && p.y > 0.0), "{:?}", &behind_a_curb()[..5]);
    }

    /// Whoever comes to a place that is taken steps aside, or falls back
    /// where there is no room to: never through a wall, never into anyone
    /// while there is a free place.
    #[test]
    fn a_walker_steps_aside_or_falls_back() {
        let mut room = Room::default();
        room.clear();
        let who = visitor(crate::tourism::TouristId::default());
        room.anyone(7, Vec2::new(5.0, 0.0), Vec2::new(5.0, 0.0), 0.0);
        let mut beside = Beside::default();
        let s = Stride { me: who, level: 0.0, start: Vec2::ZERO, base: Vec2::new(5.0, 0.0), dir: Vec2::X, side: 0.0, room: (-1.4, 1.4), back: 5.0, space: 0.75 };
        let (side, back, inside) = room.way_past(&s, &mut beside);
        assert!(!inside && back == 0.0 && (0.7..=1.0).contains(&side), "aside, to the right: {side} {back}");
        let (side, back, inside) = room.way_past(&Stride { room: (-0.2, 0.2), ..s }, &mut beside);
        assert!(!inside && side.abs() <= 0.2 && (0.4..=1.4).contains(&back), "back: {side} {back}");
        // On another level: nobody in the way.
        assert_eq!(room.way_past(&Stride { level: 6.0, ..s }, &mut beside), (0.0, 0.0, false));
        // No room at all: through them.
        assert!(room.way_past(&Stride { room: (0.0, 0.0), back: 0.0, ..s }, &mut beside).2);
    }

    /// A body leaves its spot when it goes, and a bike takes up 1.8 m.
    #[test]
    fn a_body_takes_up_the_ground_it_stands_on() {
        let mut ids: slotmap::SlotMap<CitizenId, ()> = slotmap::SlotMap::with_key();
        let (a, b) = (ids.insert(()), ids.insert(()));
        let mut room = Room::default();
        room.stand(a, Vec2::ZERO, 0.0);
        assert!(!room.free(Vec2::new(0.3, 0.0), 0.0, who(b)) && room.free(Vec2::new(0.3, 0.0), 0.0, who(a)) && room.free(Vec2::new(0.6, 0.0), 0.0, who(b)));
        room.go(a, Vec2::ZERO, Vec2::new(5.0, 0.0), 0.0);
        assert!(room.free(Vec2::ZERO, 0.0, who(b)) && !room.free(Vec2::new(5.0, 0.2), 0.0, who(b)));
        assert_eq!(room.clearance(When::Mid, Vec2::new(2.5, 0.0), 0.0, who(b), 1.0), 0.0);
        room.bike(a, Vec2::ZERO, Vec2::X, Vec2::ZERO, Vec2::X, 0.0);
        for (x, y, free) in [(1.6, 0.0, false), (1.8, 0.0, true), (0.0, 0.8, true), (0.0, 0.4, false)] {
            let off = room.bike_back_off(Vec2::new(x, y), Vec2::X, 0.0, who(b), 0.55);
            assert_eq!(off == 0.0, free, "a bike's length behind or beside it, at ({x}, {y}): {off} m");
        }
        for (x, level, far) in [(0.5, 0.0, 0.5), (1.5, 0.0, 1.5), (4.0, 0.0, 1.8), (0.0, 3.0, 1.8)] {
            let among = room.among(who(b), 1.8).nearest(Vec2::new(x, 0.0), level, Vec2::ZERO);
            assert!((among - far).abs() < 1e-3, "at {x}, {level} up: {among} from the middle of the nearest bike, not {far}");
        }
        // Looked up once for the places along a way, both abreast, or afresh for each.
        let mut along = room.among(who(b), 1.8);
        for k in 0..20 {
            for y in [0.0, 0.8] {
                let at = Vec2::new(6.0 - 0.45 * k as f32, y);
                assert_eq!(along.nearest(at, 0.0, Vec2::X * -3.6), room.among(who(b), 1.8).nearest(at, 0.0, Vec2::ZERO), "at {at}");
            }
        }
        room.leave(a);
        assert!(room.free(Vec2::ZERO, 0.0, who(b)));
    }
}
