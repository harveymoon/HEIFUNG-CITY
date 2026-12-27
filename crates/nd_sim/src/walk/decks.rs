//! [r45-crowd] The footbridges' walkways in plan: each run of decks joined end
//! to end as one line with mitered corners, how it ends, and the ground plan it
//! covers. Drawn from here (`nd_procgen::footbridge`), and the stairs start
//! past its edge (`WalkGraph::fit_stair_heads`).

use super::*;
use super::footbridge::{HEADROOM, STAIR_GRADE, STRAIGHT_HEAD};
use crate::junctions::{FOOTBRIDGE_RUN, FOOTBRIDGE_WIDTH};

/// Half a deck's width.
const HALF: f32 = FOOTBRIDGE_WIDTH * 0.5;
/// A corner sharper than this (the cosine of its turn) is not mitered.
const SHARPEST: f32 = -0.35;
/// A deck that comes to the head of its stairs within this of straight across
/// the sidewalk (the cosine) carries it; else they have a landing of their own.
const STRAIGHT_ON: f32 = 0.99;

/// A walkway in plan.
#[derive(Clone, Debug)]
pub struct DeckPlan {
    /// Its line, and whether that closes on itself.
    pub pts: Vec<Vec2>,
    pub closed: bool,
    /// An end of a footbridge on it: its height is that of this deck
    /// (`BridgeFloors::deck`).
    pub at: Vec2,
    /// How far it runs on past its first and its last point, and whether it is
    /// railed across there.
    pub past: [f32; 2],
    pub railed: [bool; 2],
}

impl DeckPlan {
    /// The line the deck is laid along: a closed ring once around and back to
    /// its start, with the first corner repeated so the seam is mitered like
    /// the rest; a free end `past` its last point.
    fn line(&self) -> Vec<Vec2> {
        let mut v = self.pts.clone();
        let n = v.len();
        if self.closed {
            v.extend([self.pts[0], self.pts[1]]);
        } else {
            let (d0, d1) = ((v[0] - v[1]).normalize_or_zero(), (v[n - 1] - v[n - 2]).normalize_or_zero());
            v[0] += d0 * self.past[0];
            v[n - 1] += d1 * self.past[1];
        }
        v
    }

    /// The line `o` to its right.
    pub fn beside(&self, o: f32) -> Vec<Vec2> {
        geom::offset_polyline(&self.line(), o).split_off(self.closed as usize)
    }

    /// Its deck, leg by leg.
    pub fn legs(&self) -> Vec<[Vec2; 4]> {
        let (l, r) = (self.beside(-HALF), self.beside(HALF));
        (1..l.len()).map(|i| [l[i - 1], l[i], r[i], r[i - 1]]).collect()
    }
}

impl WalkGraph {
    /// The walkways: each run of decks joined end to end, cut in two where
    /// stairs go down (the deck they belong to ends square over their head, the
    /// other at its middle), where it turns back on itself, or where its
    /// corners stand closer than their miters reach (two bridges whose ends
    /// cross at a sharp corner; there both run on over the corner). And the
    /// landings of the stairs that no deck comes straight to. (A bridge between
    /// two such corners was drawn with no width at all: people walked on air.)
    pub fn deck_plans(&self) -> Vec<DeckPlan> {
        let ends = |p: Vec2| self.footbridges.iter().flat_map(|f| [(f, 0), (f, 1)]).filter(move |(f, i)| f.top[*i] == p);
        let stairs = |p: Vec2| ends(p).find(|(f, i)| f.stairs[*i].kind != StairKind::None);
        // How the deck from `to` ends at `p`: how far past it, and whether it
        // is railed across (not on to a raised path).
        let end = |p: Vec2, to: Vec2| match stairs(p) {
            Some((f, i)) if f.top[1 - i] == to && !f.has_landing(i) => (f.stairs[i].deck_past(), true),
            Some(_) => (0.0, false),
            None => (HALF, !ends(p).any(|(f, i)| f.path_join.is_some_and(|j| j.0 == i))),
        };
        let mut out = Vec::new();
        for (mut pts, closed) in self.deck_runs() {
            let (at, n) = (pts[0], pts.len());
            // How far the miter of the corner at `i` reaches along its legs;
            // None: it is no corner.
            let reach = |pts: &[Vec2], i: usize| {
                if !closed && (i == 0 || i == n - 1) {
                    return None;
                }
                let (d, e) = ((pts[i] - pts[(i + n - 1) % n]).normalize_or_zero(), (pts[(i + 1) % n] - pts[i]).normalize_or_zero());
                Some(if d.dot(e) < SHARPEST || stairs(pts[i]).is_some() { f32::INFINITY } else { HALF * d.perp_dot(e).abs() / (1.0 + d.dot(e)) })
            };
            let mut cut: Vec<bool> = (0..n).map(|i| reach(&pts, i).is_some_and(|r| r.is_infinite())).collect();
            for i in 0..n {
                let j = (i + 1) % n;
                let r = [i, j].map(|k| if cut[k] { 0.0 } else { reach(&pts, k).unwrap_or(0.0) });
                if r[0] + r[1] > pts[i].distance(pts[j]) {
                    (cut[i], cut[j]) = (cut[i] || r[0] > 0.05, cut[j] || r[1] > 0.05);
                }
            }
            // From one cut to the next (a ring from its first cut around to it).
            if let Some(first) = cut.iter().position(|c| *c).filter(|_| closed) {
                pts.rotate_left(first);
                cut.rotate_left(first);
                pts.push(pts[0]);
                cut.push(true);
            } else if closed {
                out.push(DeckPlan { pts, closed, at, past: [0.0; 2], railed: [false; 2] });
                continue;
            }
            let mut from = 0;
            for k in 1..pts.len() {
                if cut[k] || k + 1 == pts.len() {
                    let (a, b) = (end(pts[from], pts[from + 1]), end(pts[k], pts[k - 1]));
                    out.push(DeckPlan { pts: pts[from..=k].to_vec(), closed: false, at, past: [a.0, b.0], railed: [a.1, b.1] });
                    from = k;
                }
            }
        }
        for (f, i) in self.footbridges.iter().flat_map(|f| [(f, 0), (f, 1)]).filter(|(f, i)| f.has_landing(*i)) {
            let (st, top) = (&f.stairs[i], f.top[i]);
            out.push(DeckPlan { pts: vec![top - st.out * HALF, top], closed: false, at: top, past: [0.0, st.deck_past()], railed: [true; 2] });
        }
        out
    }

    /// Where each straight flight leaves the decks: past the edge of every one
    /// that lies over its way from the end of its own, whatever angle they come
    /// in at, and of the next one, too, where nobody could walk down under that.
    /// (It left half the deck's width on from the end: with decks at an angle
    /// there was a hole before the first step, or a deck over it.)
    pub(super) fn fit_stair_heads(&mut self) {
        let legs: Vec<[Vec2; 4]> = self.deck_plans().iter().flat_map(|d| d.legs()).collect();
        for f in &mut self.footbridges {
            for (st, top) in f.stairs.iter_mut().zip(f.top).filter(|(st, _)| st.kind == StairKind::Straight) {
                let (along, aside) = (st.along, st.along.perp() * (HALF - STRINGER));
                let (from, to) = (top.min(top + along * FOOTBRIDGE_RUN), top.max(top + along * FOOTBRIDGE_RUN));
                let mut over: Vec<(f32, f32)> = legs
                    .iter()
                    .filter(|q| geom::boxes_overlap(geom::bounds(&q[..]), (from, to), HALF))
                    .filter_map(|q| {
                        let on = geom::clip_half_plane(&geom::clip_half_plane(q, top + aside, aside), top - aside, -aside);
                        (on.len() > 2).then(|| geom::extents(&on, along)).map(|(lo, hi)| (lo - top.dot(along), hi - top.dot(along)))
                    })
                    .collect();
                over.sort_by(|a, b| a.0.total_cmp(&b.0));
                let under = HEADROOM / STAIR_GRADE;
                let head = over.into_iter().filter(|o| o.1 > 0.0).fold(STRAIGHT_HEAD, |head, (lo, hi)| if lo < head + under { head.max(hi) } else { head });
                st.head = head.min(FOOTBRIDGE_RUN * 0.5);
            }
        }
    }
}

impl Footbridge {
    /// Do the stairs at end `i` have a landing of their own: a tower whose deck
    /// does not come straight to its head.
    fn has_landing(&self, i: usize) -> bool {
        let st = &self.stairs[i];
        matches!(st.kind, StairKind::Switchback | StairKind::Spiral) && (self.top[i] - self.top[1 - i]).normalize_or_zero().dot(st.out) < STRAIGHT_ON
    }
}
