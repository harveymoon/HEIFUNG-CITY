//! [r42-bridges] Bridges over water: the kinds the player picks from, the
//! spans each can carry, how one is laid out (piers, towers, main spans, how
//! high its deck climbs), and what a road, railway or path costs to build.
//!
//! One crossing of the water by one way is a [`BridgeSpan`]: the pieces of
//! the way from one bank to the other (`World::bridges`, worked out with the
//! road heights). The player's pick for a way of a project is
//! [`Bridges::chosen`] until it is built; what stands keeps its kind by its
//! place ([`Bridges::standing`]), whatever is done to the way it carries. A
//! bridge with neither (every one from before the choice, and what the game
//! lays by itself) is plain girders.
//! `nd_procgen::bridges` draws what is laid out here, `World::road_height`
//! carries cars, trains and walkers on it, and ships are held to its room
//! (`World::low_bridge_on`).

use crate::landscape::{Landscape, BRIDGE_CLEARANCE, WATER_LEVEL};
use crate::ports::ShipKind;
use crate::roads::{self, NodeId, RoadKind, RoadNetwork, SegmentId, WaySpec};
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// What carries a way over the water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BridgeKind {
    /// Beams from pier to pier, about 28 m apart: the cheap one, any length.
    #[default]
    Girder,
    /// A haunched concrete box from pier to pier, 45 to 110 m apart.
    BoxGirder,
    /// Steel trusses either side of the deck, up to 120 m a span.
    Truss,
    /// Concrete arches under the deck.
    DeckArch,
    /// A steel arch over the deck, which hangs from it.
    TiedArch,
    /// One tower, its cables fanning down to the deck both ways.
    CableStayed,
    /// Two towers with the main span between them.
    CableStayedTwin,
    /// Two towers, main cables over them, hangers down to the deck.
    Suspension,
}

impl BridgeKind {
    /// Every kind, simple and cheap first.
    pub const ALL: [BridgeKind; 8] = [BridgeKind::Girder, BridgeKind::BoxGirder, BridgeKind::Truss, BridgeKind::DeckArch, BridgeKind::TiedArch, BridgeKind::CableStayed, BridgeKind::CableStayedTwin, BridgeKind::Suspension];

    pub fn key(self) -> &'static str {
        match self {
            BridgeKind::Girder => "girder",
            BridgeKind::BoxGirder => "box_girder",
            BridgeKind::Truss => "truss",
            BridgeKind::DeckArch => "deck_arch",
            BridgeKind::TiedArch => "tied_arch",
            BridgeKind::CableStayed => "cable_stayed",
            BridgeKind::CableStayedTwin => "cable_stayed_two",
            BridgeKind::Suspension => "suspension",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BridgeKind::Girder => "Girder",
            BridgeKind::BoxGirder => "Box girder",
            BridgeKind::Truss => "Truss",
            BridgeKind::DeckArch => "Deck arch",
            BridgeKind::TiedArch => "Tied arch",
            BridgeKind::CableStayed => "Cable-stayed, one tower",
            BridgeKind::CableStayedTwin => "Cable-stayed, two towers",
            BridgeKind::Suspension => "Suspension",
        }
    }

    /// In a sentence: "a girder bridge".
    pub fn noun(self) -> &'static str {
        match self {
            BridgeKind::Girder => "a girder bridge",
            BridgeKind::BoxGirder => "a box girder bridge",
            BridgeKind::Truss => "a truss bridge",
            BridgeKind::DeckArch => "a deck arch bridge",
            BridgeKind::TiedArch => "a tied arch bridge",
            BridgeKind::CableStayed => "a cable-stayed bridge with one tower",
            BridgeKind::CableStayedTwin => "a cable-stayed bridge with two towers",
            BridgeKind::Suspension => "a suspension bridge",
        }
    }

    /// One line for the tool's hover.
    pub fn hint(self) -> &'static str {
        match self {
            BridgeKind::Girder => "Plain concrete beams on piers every 28 m or so: the cheapest, any length and any bend. Its deck stays level, 7 m over the water: only small boats have room (a ship with no other way still sails through).",
            BridgeKind::BoxGirder => "A deep concrete box, haunched over piers 45 to 110 m apart, with a gentle crest (level where it meets another bridge): fewer piers in the water. From 45 m.",
            BridgeKind::Truss => "Steel trusses either side of the deck, up to 120 m a span: the railway classic. From 40 m, straight.",
            BridgeKind::DeckArch => "Concrete arches under the deck, as wide as the deck's height over the water allows. From 24 m, straight.",
            BridgeKind::TiedArch => "A steel arch up to 220 m wide over the deck, which hangs from it. From 50 m, straight.",
            BridgeKind::CableStayed => "One tall tower mid-water, its cables fanning down to the deck. 90 to 500 m, straight; lit at night.",
            BridgeKind::CableStayedTwin => "Two towers with a clear main span between them. 220 to 1,800 m, straight; lit at night.",
            BridgeKind::Suspension => "Two towers, two main cables and hangers: the longest clear span and the most expensive. 320 to 3,200 m, straight; lit at night.",
        }
    }

    pub fn parse(s: &str) -> Option<BridgeKind> {
        let k = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        Self::ALL.into_iter().find(|b| b.key() == k)
    }

    /// The cheap, plain ones; the rest are landmarks and cost more.
    pub fn simple(self) -> bool {
        matches!(self, BridgeKind::Girder | BridgeKind::BoxGirder)
    }

    /// Steel or cables stand over its deck: nothing passes over it.
    fn framed(self) -> bool {
        !matches!(self, BridgeKind::Girder | BridgeKind::BoxGirder | BridgeKind::DeckArch)
    }

    /// Price of a square meter of its deck at its shortest spans, piers and
    /// towers apart.
    fn deck_price(self) -> f32 {
        match self {
            BridgeKind::Girder => 3.5,
            BridgeKind::BoxGirder => 5.0,
            BridgeKind::Truss => 6.5,
            BridgeKind::DeckArch => 7.0,
            BridgeKind::TiedArch => 8.5,
            BridgeKind::CableStayed => 10.0,
            BridgeKind::CableStayedTwin => 11.0,
            BridgeKind::Suspension => 12.0,
        }
    }

    /// Lengths from bank to bank it can carry a way of `way` over, meters.
    fn lengths(self, way: RoadKind) -> (f32, f32) {
        let (lo, hi) = match self {
            BridgeKind::Girder => (0.0, f32::INFINITY),
            BridgeKind::BoxGirder => (45.0, f32::INFINITY),
            BridgeKind::Truss => (40.0, 1500.0),
            BridgeKind::DeckArch => (24.0, 1500.0),
            BridgeKind::TiedArch => (50.0, 1200.0),
            BridgeKind::CableStayed => (90.0, 500.0),
            BridgeKind::CableStayedTwin => (220.0, 1800.0),
            BridgeKind::Suspension => (320.0, 3200.0),
        };
        // A footbridge is light: slim cables hold shorter spans.
        if way == RoadKind::Path && matches!(self, BridgeKind::CableStayed | BridgeKind::CableStayedTwin | BridgeKind::Suspension) {
            (lo * 0.4, hi * 0.6)
        } else {
            (lo, hi)
        }
    }
}

/// [sc-cross] Depth of a road bridge's deck under its road surface, meters,
/// as drawn: the slab and its beams, away from a haunch.
pub const BRIDGE_DECK_DEPTH: f32 = 1.4;
/// Piers of a plain girder bridge stand about this far apart, meters.
pub const GIRDER_SPAN: f32 = 28.0;
/// Degrees a way may bend over the water on a bridge that must be straight.
pub const MAX_BEND: f32 = 4.0;
/// Deck height over the water that clears every ship in the game: the car
/// ferry's 14.2 m air draft, the deck and a margin.
pub const SHIP_DECK: f32 = 14.2 + BRIDGE_DECK_DEPTH + 1.4;
/// What a railway's deck costs against a street's of the same width.
const RAIL_LOAD: f32 = 1.6;
/// How far under the road the top of a deck arch's ribs lies at mid-span.
const RIB_DROP: f32 = 0.9;
/// No pier stands closer to the bank than this, meters.
const END_CLEAR: f32 = 6.0;

/// The part of a way from one bank to the other, before a kind is given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// From abutment to abutment along the way, meters.
    pub len: f32,
    /// How far the way turns over the water, degrees.
    pub bend: f32,
    /// Where another way joins it over the water.
    pub joined: Option<Vec2>,
    /// It ends on another bridge's deck, out over the water or on the bank.
    pub on_deck: bool,
    /// Another way passes over it: the most its deck may climb mid-water
    /// and stay clear of that way, and where that is.
    pub headroom: Option<(f32, Vec2)>,
    /// The share of it on the city's land: past that it runs on to
    /// elsewhere, at elsewhere's expense.
    pub owned: f32,
    /// The water's depth at its deepest, meters.
    pub depth: f32,
    /// Heights of the deck at the two banks.
    pub ends: [f32; 2],
    pub way: RoadKind,
    /// Half the deck's width.
    pub hw: f32,
    pub middle: Vec2,
}

/// How a kind stands in the water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Where its piers stand, meters from the first bank.
    pub piers: Vec<f32>,
    /// Where its towers stand.
    pub towers: Vec<f32>,
    /// The spans its trusses, arches or cables carry (from, to).
    pub mains: Vec<(f32, f32)>,
    /// How far the deck climbs over the line between the banks, mid-water.
    pub crest: f32,
    /// Height of its towers, trusses or arch over the deck, meters.
    pub height: f32,
    /// How deep the deck hangs under the road at mid-water, meters.
    pub depth: f32,
    /// Width of a tower's legs where they pass the deck, meters.
    pub leg: f32,
}

impl Layout {
    /// Half a tower's footing along the bridge, meters.
    pub fn tower_footing(&self) -> f32 {
        self.leg * 1.4 + 1.4
    }

    /// The clear ways for ships: between two piers or towers, or a pier and
    /// the bank.
    fn clear_ways(&self, len: f32) -> Vec<(f32, f32)> {
        let mut at: Vec<f32> = self.piers.iter().chain(&self.towers).copied().chain([0.0, len]).collect();
        at.sort_by(f32::total_cmp);
        at.windows(2).map(|w| (w[0], w[1])).collect()
    }

    /// The width of the widest of them.
    pub fn widest(&self, len: f32) -> f32 {
        self.clear_ways(len).iter().map(|w| w.1 - w.0).fold(0.0, f32::max)
    }
}

/// The middle and the two sides of what passes, `width` meters wide, under
/// a bridge `len` meters long at `s`.
pub fn across(s: f32, width: f32, len: f32) -> impl Iterator<Item = f32> {
    [-0.5, 0.0, 0.5].into_iter().map(move |k| (s + width * k).clamp(0.0, len))
}

/// Depth of a deck arch's ribs at mid-span.
fn rib_depth(span: f32) -> f32 {
    (span / 45.0).clamp(0.55, 1.6)
}

/// Steepest a bridge's own deck climbs to its crest.
fn crest_grade(way: RoadKind) -> f32 {
    match way {
        RoadKind::Rail => 0.02,
        RoadKind::Street | RoadKind::Path => 0.05,
    }
}

impl Crossing {
    /// Its deck meets another bridge's.
    pub fn meets(&self) -> bool {
        self.joined.is_some() || self.on_deck
    }

    /// How `kind` would stand here, or why it cannot.
    pub fn layout(&self, kind: BridgeKind) -> Result<Layout, String> {
        let len = self.len;
        let (lo, hi) = kind.lengths(self.way);
        if len < lo || len > hi {
            let range = if hi.is_finite() { format!("of {lo:.0} to {hi:.0} m") } else { format!("of {lo:.0} m or more") };
            return Err(format!("it takes a crossing {range}, this one is {len:.0} m"));
        }
        if !kind.simple() {
            if self.joined.is_some() {
                return Err("another way joins it over the water".into());
            }
            if self.headroom.is_some() && kind.framed() {
                return Err("another way passes over it there".into());
            }
            if self.bend > MAX_BEND {
                return Err(format!("it must run straight over the water, this way turns {:.0} degrees there", self.bend));
            }
        }
        let mut out = Layout { depth: BRIDGE_DECK_DEPTH, ..Default::default() };
        // The crest: as high as the way's grade takes it from the banks, up
        // to what clears every ship and stays under what passes over it. A
        // plain girder deck stays level, and so does any that meets
        // another's: the two lie side by side for a way there, and must do
        // so at one height.
        if kind != BridgeKind::Girder && !self.meets() {
            let base = 0.5 * (self.ends[0] + self.ends[1]);
            let climb = (crest_grade(self.way) * len * 0.25).min((WATER_LEVEL + SHIP_DECK - base).max(0.0));
            out.crest = climb.min(self.headroom.map_or(f32::INFINITY, |h| h.0));
        }
        let even = |s0: f32, s1: f32, n: usize| (1..n).map(move |k| s0 + (s1 - s0) * k as f32 / n as f32);
        let girders = |s0: f32, s1: f32| even(s0, s1, ((s1 - s0) / GIRDER_SPAN).ceil().max(1.0) as usize);
        match kind {
            BridgeKind::Girder => out.piers.extend(girders(0.0, len)),
            BridgeKind::BoxGirder => {
                // End spans of 0.7 of the inner ones, as a balanced
                // cantilever is built.
                if len > 75.0 {
                    let want = (len * 0.3).clamp(45.0, 110.0);
                    let inner = (len / want - 1.4).ceil().max(1.0);
                    let main = len / (inner + 1.4);
                    out.piers.extend((0..=inner as usize).map(|k| main * (0.7 + k as f32)));
                }
            }
            BridgeKind::Truss => {
                let n = (len / 120.0).ceil().max(1.0) as usize;
                out.piers.extend(even(0.0, len, n));
                let span = len / n as f32;
                out.mains = (0..n).map(|k| (span * k as f32, span * (k + 1) as f32)).collect();
                // Room for the traffic under the top bracing.
                out.height = if self.way == RoadKind::Path { (span / 16.0).clamp(2.8, 5.0) } else { (span / 10.0).clamp(6.8, 13.0) };
            }
            BridgeKind::DeckArch => {
                // An arch rises an eighth of its span at the least, from
                // just over the water to under the deck.
                let room = self.ends[0].min(self.ends[1]) - BRIDGE_DECK_DEPTH - WATER_LEVEL - 1.0;
                let want = (room * 8.0).clamp(24.0, 200.0);
                let n = (len / want).ceil().max(1.0) as usize;
                out.piers.extend(even(0.0, len, n));
                let span = len / n as f32;
                out.mains = (0..n).map(|k| (span * k as f32, span * (k + 1) as f32)).collect();
                out.depth = RIB_DROP + rib_depth(span);
            }
            BridgeKind::TiedArch => {
                let main = if len <= 220.0 { len } else { (len * 0.4).clamp(90.0, 220.0) };
                let (s0, s1) = ((len - main) * 0.5, (len + main) * 0.5);
                if main < len {
                    out.piers.extend(girders(0.0, s0));
                    out.piers.extend([s0, s1]);
                    out.piers.extend(girders(s1, len));
                }
                out.mains = vec![(s0, s1)];
                out.height = main * 0.18;
            }
            BridgeKind::CableStayed => {
                out.towers = vec![len * 0.5];
                out.mains = vec![(0.0, len)];
                out.height = (len * 0.21).max(8.0);
                out.leg = (out.height / 26.0).clamp(0.7, 3.4);
            }
            BridgeKind::CableStayedTwin => {
                let side = len * 0.24;
                out.towers = vec![side, len - side];
                out.mains = vec![(side, len - side)];
                out.height = ((len - side * 2.0) * 0.23).max(8.0);
                out.leg = (out.height / 26.0).clamp(0.7, 3.4);
                // A pier halfway along each side span holds the main span's pull.
                if side > 90.0 {
                    out.piers = vec![side * 0.5, len - side * 0.5];
                }
            }
            BridgeKind::Suspension => {
                let side = len * 0.2;
                out.towers = vec![side, len - side];
                out.mains = vec![(side, len - side)];
                out.height = ((len - side * 2.0) * 0.11 + 5.0).max(8.0);
                out.leg = (out.height / 17.0).clamp(0.8, 4.2);
            }
        }
        out.piers.retain(|s| *s > END_CLEAR && *s < len - END_CLEAR);
        Ok(out)
    }

    /// `kind` as it stands here, or girders where it cannot.
    pub fn fitted(&self, kind: BridgeKind) -> (BridgeKind, Layout) {
        match self.layout(kind) {
            Ok(l) => (kind, l),
            Err(_) => (BridgeKind::Girder, self.layout(BridgeKind::Girder).unwrap_or_default()),
        }
    }

    /// What `kind` costs the city here: its deck by the square meter, more
    /// the wider its spans, and every pier and tower by how deep the water
    /// is, for the share of it on the city's land.
    pub fn price(&self, kind: BridgeKind, layout: &Layout) -> f32 {
        let width = self.hw * 2.0;
        let span = layout.widest(self.len);
        let reach = 0.8 + 0.2 * (span / GIRDER_SPAN).max(1.0).ln() + span / 1500.0;
        // Trains weigh several times what a street's traffic does.
        let load = if self.way == RoadKind::Rail { RAIL_LOAD } else { 1.0 };
        let deck = self.len * width * kind.deck_price() * load * reach.max(1.0);
        let sunk = 1.0 + self.depth.max(0.0) / 5.0;
        let pier = 9.0 * width * sunk;
        (deck + layout.piers.len() as f32 * pier + layout.towers.len() as f32 * layout.height * width * 4.0 * sunk) * self.owned
    }

    /// Every kind here: what it costs, or why it does not fit.
    pub fn offers(&self) -> Vec<BridgeOffer> {
        BridgeKind::ALL
            .into_iter()
            .map(|kind| match self.layout(kind) {
                Ok(l) => {
                    let (price, span) = (self.price(kind, &l), l.widest(self.len));
                    // The ships are judged under it as they are when it stands.
                    let b = BridgeSpan { way: None, kind, crossing: *self, layout: l, pieces: Vec::new(), nodes: Vec::new(), line: Vec::new(), at: Vec::new() };
                    let tallest = [ShipKind::CarFerry, ShipKind::Freighter, ShipKind::Ferry].into_iter().find(|s| b.room(s.hull().lane()) >= s.air_draft());
                    BridgeOffer { kind, price, span, room: b.room(ShipKind::CarFerry.hull().lane()), tallest, unfit: None }
                }
                Err(why) => BridgeOffer { kind, price: 0.0, span: 0.0, room: 0.0, tallest: None, unfit: Some(why) },
            })
            .collect()
    }
}

/// One kind of bridge offered for a way.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeOffer {
    pub kind: BridgeKind,
    /// Its price over all the way's crossings.
    pub price: f32,
    /// The widest clear way between its supports, meters.
    pub span: f32,
    /// Room over the water across the lane of the widest ship, meters.
    pub room: f32,
    /// The tallest ship that passes under it.
    pub tallest: Option<ShipKind>,
    /// Why it cannot be built here.
    pub unfit: Option<String>,
}

impl BridgeOffer {
    /// Which ships pass under it.
    pub fn ships(&self) -> &'static str {
        match self.tallest {
            Some(ShipKind::CarFerry) => "every ship passes",
            Some(ShipKind::Freighter) => "freighters pass, car ferries do not",
            Some(_) => "ferries pass, freighters do not",
            None => "only small boats pass",
        }
    }
}

/// The offers for a way over all its crossings: a kind fits when it can
/// carry the longest one; shorter ones it cannot carry stand on girders.
pub fn offers_over(crossings: &[Crossing]) -> Vec<BridgeOffer> {
    let Some(longest) = crossings.iter().max_by(|a, b| a.len.total_cmp(&b.len)) else { return Vec::new() };
    let mut out = longest.offers();
    for o in out.iter_mut().filter(|o| o.unfit.is_none()) {
        o.price = price_over(crossings, o.kind);
    }
    out
}

/// What `kind` costs over all of a way's crossings.
pub fn price_over(crossings: &[Crossing], kind: BridgeKind) -> f32 {
    crossings
        .iter()
        .map(|c| {
            let (k, l) = c.fitted(kind);
            c.price(k, &l)
        })
        .sum()
}

/// One bridge as built: a way's pieces from bank to bank.
#[derive(Clone, Debug)]
pub struct BridgeSpan {
    pub way: Option<u64>,
    pub kind: BridgeKind,
    pub crossing: Crossing,
    pub layout: Layout,
    /// Its pieces in order, each with whether it runs from its `a` to its `b`.
    pub pieces: Vec<(SegmentId, bool)>,
    /// The nodes it runs through, their places, and how far along each is.
    pub nodes: Vec<NodeId>,
    pub line: Vec<Vec2>,
    pub at: Vec<f32>,
}

impl BridgeSpan {
    pub fn len(&self) -> f32 {
        self.crossing.len
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The point `s` meters along it and the way it runs there.
    pub fn point(&self, s: f32) -> (Vec2, Vec2) {
        let k = self.piece_at(s);
        let (a, b) = (self.line[k], self.line[k + 1]);
        let l = (self.at[k + 1] - self.at[k]).max(1e-3);
        (a.lerp(b, ((s - self.at[k]) / l).clamp(0.0, 1.0)), (b - a).normalize_or_zero())
    }

    fn piece_at(&self, s: f32) -> usize {
        self.at[1..self.at.len() - 1].partition_point(|&a| a <= s)
    }

    /// Height of its deck `s` meters along, on the road heights given.
    pub fn deck(&self, s: f32, roads: &RoadNetwork, z: &[f32], inner: &[Vec<(f32, f32)>]) -> f32 {
        let k = self.piece_at(s);
        let l = (self.at[k + 1] - self.at[k]).max(1e-3);
        let t = ((s - self.at[k]) / l).clamp(0.0, 1.0);
        let (sid, forward) = self.pieces[k];
        crate::landscape::way_height(roads, z, inner, sid, if forward { t } else { 1.0 - t })
    }

    /// Height of the line between its banks at `s`, and the share of its
    /// crest that stands over it there.
    fn rise(&self, s: f32) -> (f32, f32) {
        let u = (s / self.crossing.len.max(1e-3)).clamp(0.0, 1.0);
        (self.crossing.ends[0] + (self.crossing.ends[1] - self.crossing.ends[0]) * u, 4.0 * u * (1.0 - u))
    }

    /// Height of its deck `s` meters along as it is laid out: the line
    /// between its banks and the crest.
    pub fn profile(&self, s: f32) -> f32 {
        let (line, share) = self.rise(s);
        line + self.layout.crest * share
    }

    /// Height of its deck mid-water.
    pub fn top(&self) -> f32 {
        self.profile(self.crossing.len * 0.5)
    }

    /// It is more than a plain level deck: works beside it must leave it so.
    pub fn stands_high(&self) -> bool {
        !self.kind.simple() || self.layout.crest > 0.0
    }

    /// Hold its crest under what passes over it: `crossings` of the network
    /// it is in, by the piece below, `z` the height of the road at a node.
    fn hold_under(&mut self, roads: &RoadNetwork, crossings: &BTreeMap<SegmentId, Vec<&roads::Crossing>>, z: &impl Fn(NodeId) -> f32) {
        for (k, (piece, forward)) in self.pieces.iter().enumerate() {
            for c in crossings.get(piece).into_iter().flatten() {
                let over = roads.segment(c.upper.0);
                let room = z(over.a) + (z(over.b) - z(over.a)) * c.upper.1 - crate::landscape::crossing_clearance(roads, c);
                let s = self.at[k] + (self.at[k + 1] - self.at[k]) * if *forward { c.lower.1 } else { 1.0 - c.lower.1 };
                // Clear of it all the way across.
                let half = deck_half(over);
                let climb = [s - half, s, s + half].into_iter().map(|s| self.rise(s)).map(|(line, share)| (room - line) / share.max(0.02)).fold(f32::INFINITY, f32::min);
                let most = &mut self.crossing.headroom;
                if most.is_none_or(|m| climb < m.0) {
                    *most = Some((climb.max(0.0), c.at));
                }
            }
        }
    }

    /// A deck arch's ribs at `s`: heights of their top and underside, from
    /// just over the water at the piers to just under the deck at mid-span.
    pub fn rib(&self, s: f32) -> Option<(f32, f32)> {
        if self.kind != BridgeKind::DeckArch {
            return None;
        }
        let (s0, s1) = *self.layout.mains.iter().find(|m| s <= m.1).or(self.layout.mains.last())?;
        let (span, mid) = (s1 - s0, (s0 + s1) * 0.5);
        let deep = rib_depth(span);
        let spring = WATER_LEVEL + 1.0;
        let crown = self.profile(mid) - RIB_DROP - deep;
        let u = ((s - s0) / span).clamp(0.0, 1.0);
        let top = spring + (crown - spring).max(0.5) * 4.0 * u * (1.0 - u) + deep;
        // Thicker toward its feet.
        Some((top, top - deep * (1.0 + 0.5 * (2.0 * u - 1.0).powi(2))))
    }

    /// Room over the water across `width` meters where there is most of it:
    /// in the middle of a clear way (an arch comes down either side of its
    /// crown). A ship is given its lane (`HullNeeds::lane`).
    pub fn room(&self, width: f32) -> f32 {
        let len = self.crossing.len;
        let under = |s: f32| self.profile(s) - self.depth_at(s) - WATER_LEVEL;
        let over = |mid: f32| across(mid, width, len).map(under).fold(f32::INFINITY, f32::min);
        self.layout.clear_ways(len).iter().map(|w| over((w.0 + w.1) * 0.5)).fold(f32::NEG_INFINITY, f32::max)
    }

    /// How far its underside hangs under the road at `s`, meters: the deck,
    /// a box girder's haunch over its piers, an arch's ribs.
    pub fn depth_at(&self, s: f32) -> f32 {
        if let Some((_, under)) = self.rib(s) {
            return self.profile(s) - under;
        }
        if self.kind != BridgeKind::BoxGirder {
            return BRIDGE_DECK_DEPTH;
        }
        let len = self.crossing.len;
        let mut from = 0.0;
        for to in self.layout.piers.iter().copied().chain([len]) {
            if s <= to || to == len {
                let span = (to - from).max(1e-3);
                let u = ((s - from) / span).clamp(0.0, 1.0);
                // Deep over the piers, slim at mid-span and at the banks.
                let deep = (span / 20.0).clamp(1.2, 4.2);
                let l = if from == 0.0 { 0.0 } else { (1.0 - u * 2.0).max(0.0) };
                let r = if to == len { 0.0 } else { (u * 2.0 - 1.0).max(0.0) };
                return BRIDGE_DECK_DEPTH + 0.4 + deep * (l * l + r * r);
            }
            from = to;
        }
        BRIDGE_DECK_DEPTH
    }
}

/// A bridge that stands, as a save keeps it: its line from bank to bank,
/// what it carries, half its deck's width and its kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    pub line: Vec<Vec2>,
    pub way: RoadKind,
    pub hw: f32,
    pub kind: BridgeKind,
}

/// The city's bridges.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bridges {
    /// The kind picked for each way of a project (by its number in the
    /// plan), for the water it has no bridge over yet. It is let go once
    /// the project is built or thrown away: the next one is asked for again.
    #[serde(default)]
    pub chosen: BTreeMap<u64, BridgeKind>,
    /// What stands, in the order of `spans`: a crossing of the same water
    /// keeps its kind (`World::bridge_standing`).
    #[serde(default)]
    pub standing: Vec<Standing>,
    /// Every bridge over water as it stands (`World::rebuild_road_heights`).
    #[serde(skip)]
    pub spans: Vec<BridgeSpan>,
}

/// Half the width of the deck under a piece: its carriageway and sidewalks
/// (a highway's or a slip road's: its shoulders and barriers).
pub fn deck_half(seg: &crate::roads::Segment) -> f32 {
    let motorway = seg.is_motorway() || seg.ring;
    seg.half_width() + if seg.is_street() && !motorway { crate::zoning::SIDEWALK } else { 0.6 }
}

/// Every bridge over water in `roads` (its bridges marked,
/// `World::mark_bridges_on`): each way's runs of pieces from bank to bank,
/// in the order the pieces were laid. `keep`: only the ways it takes. `z`:
/// the height of the road at a node, before any crest. `crossings`: where
/// ways of `roads` pass over each other (`RoadNetwork::grade_crossings`).
/// `kind`: what each is to stand as (`World::kind_of_span`); girders where
/// that cannot carry it.
pub fn spans_of(land: &Landscape, roads: &RoadNetwork, kind: impl Fn(&BridgeSpan) -> BridgeKind, keep: impl Fn(Option<u64>) -> bool, z: impl Fn(NodeId) -> f32, crossings: &[roads::Crossing]) -> Vec<BridgeSpan> {
    let mut out = Vec::new();
    if land.is_flat() {
        return out;
    }
    let mut below: BTreeMap<SegmentId, Vec<&roads::Crossing>> = BTreeMap::new();
    for c in crossings {
        below.entry(c.lower.0).or_default().push(c);
    }
    let over = |s: &crate::roads::Segment| s.alive && s.bridge && !s.viaduct;
    let mut taken = vec![false; roads.segments.len()];
    // The next piece of the same way over the water past node `n` (none
    // where the way forks: it crosses its own line there).
    let next = |sid: SegmentId, n: NodeId, taken: &[bool]| {
        let way = roads.segment(sid).way;
        let mut on = roads.node(n).segments.iter().copied().filter(|&o| o != sid && !taken[o.0 as usize] && roads.segment(o).way == way && over(roads.segment(o)));
        let first = on.next()?;
        on.next().is_none().then_some(first)
    };
    for (sid, seg) in roads.alive_segments() {
        if !over(seg) || taken[sid.0 as usize] || !keep(seg.way) {
            continue;
        }
        taken[sid.0 as usize] = true;
        let mut pieces = VecDeque::from([(sid, true)]);
        let mut nodes = VecDeque::from([seg.a, seg.b]);
        let mut end = sid;
        while let Some(o) = next(end, nodes[nodes.len() - 1], &taken) {
            taken[o.0 as usize] = true;
            let s = roads.segment(o);
            let forward = s.a == nodes[nodes.len() - 1];
            pieces.push_back((o, forward));
            nodes.push_back(if forward { s.b } else { s.a });
            end = o;
        }
        end = sid;
        while let Some(o) = next(end, nodes[0], &taken) {
            taken[o.0 as usize] = true;
            let s = roads.segment(o);
            let forward = s.b == nodes[0];
            pieces.push_front((o, forward));
            nodes.push_front(if forward { s.a } else { s.b });
            end = o;
        }
        let (pieces, nodes): (Vec<_>, Vec<_>) = (pieces.into(), nodes.into());
        let line: Vec<Vec2> = nodes.iter().map(|n| roads.node(*n).pos).collect();
        let mut at = vec![0.0f32];
        let (mut depth, mut bend, mut owned) = (0.0f32, 0.0f32, 0.0f32);
        for (k, w) in line.windows(2).enumerate() {
            let len = w[0].distance(w[1]);
            at.push(at[k] + len);
            let n = (len / 12.0).ceil().max(1.0) as usize;
            depth = (0..=n).map(|k| WATER_LEVEL - land.height(w[0].lerp(w[1], k as f32 / n as f32))).fold(depth, f32::max);
            owned += len / n as f32 * (0..n).filter(|k| land.owns(w[0].lerp(w[1], (*k as f32 + 0.5) / n as f32))).count() as f32;
        }
        for w in line.windows(3) {
            let (u, v) = ((w[1] - w[0]).normalize_or_zero(), (w[2] - w[1]).normalize_or_zero());
            bend += u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
        }
        // (A bend of a hundredth of a degree is a rounding.)
        let joined = nodes[1..nodes.len() - 1].iter().map(|n| roads.node(*n)).find(|n| n.segments.iter().filter(|&&o| roads.segment(o).alive).count() > 2).map(|n| n.pos);
        let on_deck = [nodes[0], nodes[nodes.len() - 1]].iter().any(|n| roads.node(*n).segments.iter().filter(|&&o| over(roads.segment(o))).count() > 1);
        let len = at[at.len() - 1];
        let crossing = Crossing {
            len,
            bend,
            joined,
            on_deck,
            headroom: None,
            owned: (owned / len.max(1e-3)).min(1.0),
            depth,
            ends: [z(nodes[0]), z(nodes[nodes.len() - 1])],
            way: seg.kind,
            hw: pieces.iter().map(|p| deck_half(roads.segment(p.0))).fold(0.0, f32::max),
            middle: line[0],
        };
        let mut span = BridgeSpan { way: seg.way, kind: BridgeKind::Girder, crossing, layout: Layout::default(), pieces, nodes, line, at };
        span.crossing.middle = span.point(len * 0.5).0;
        span.hold_under(roads, &below, &z);
        (span.kind, span.layout) = span.crossing.fitted(kind(&span));
        out.push(span);
    }
    out
}

/// The least a bridge's deck stands at on its banks.
pub fn bank_deck() -> f32 {
    WATER_LEVEL + BRIDGE_CLEARANCE
}

// ── what road works cost ────────────────────────────────────────────────────

/// Price of a meter of lane laid on the ground (asphalt, curb and drains).
pub const LANE_COST: f32 = 1.0;
/// Price of a meter of footpath, and of railway track.
pub const PATH_COST: f32 = 0.5;
pub const TRACK_COST: f32 = 4.0;
/// Price of a cubic meter of ground dug out or filled in.
pub const EARTH_COST: f32 = 0.1;
/// Price of a square meter of raised deck on its columns, over land.
pub const VIADUCT_COST: f32 = 2.5;
/// Price of a square meter of tunnel floor bored through land.
pub const TUNNEL_COST: f32 = 5.0;
/// A tunnel under water costs this many times as much: a tube sunk in the bed.
pub const SUNK_TUNNEL: f32 = 2.0;

/// Price of a meter of way of `spec` on the ground.
pub fn surface_price(spec: WaySpec) -> f32 {
    match spec.kind {
        RoadKind::Street => LANE_COST * f32::from(spec.lanes().max(1)),
        RoadKind::Path => PATH_COST,
        RoadKind::Rail => TRACK_COST * f32::from(spec.tracks().max(1)),
    }
}

/// Price of a meter of way of `spec` in a tunnel `depth` meters down.
pub fn tunnel_price(spec: WaySpec, depth: f32, wet: bool) -> f32 {
    let width = spec.widths().carriageway * 2.0 + 3.0;
    width * TUNNEL_COST * (1.0 + depth.max(0.0) / 40.0) * if wet { SUNK_TUNNEL } else { 1.0 }
}

/// What a road (or a project's roads) costs to build.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorksCost {
    /// The way itself on the ground, with what it cuts and fills.
    pub surface: f32,
    /// Raised decks over land.
    pub viaducts: f32,
    pub tunnels: f32,
    /// Bridges over water.
    pub bridges: f32,
}

impl WorksCost {
    pub fn total(&self) -> f32 {
        self.surface + self.viaducts + self.tunnels + self.bridges
    }

    pub fn add(&mut self, o: WorksCost) {
        self.surface += o.surface;
        self.viaducts += o.viaducts;
        self.tunnels += o.tunnels;
        self.bridges += o.bridges;
    }

    /// Its parts by name, none that cost nothing.
    pub fn parts(&self) -> Vec<(&'static str, f32)> {
        [("roads", self.surface), ("viaducts", self.viaducts), ("tunnels", self.tunnels), ("bridges", self.bridges)].into_iter().filter(|p| p.1 >= 0.5).collect()
    }

    /// "$12,300 (roads $1,200, bridges $11,100)".
    pub fn line(&self) -> String {
        let money = |v: f32| crate::fmt::dollars(v.into());
        let parts = self.parts();
        if parts.len() < 2 {
            return money(self.total());
        }
        format!("{} ({})", money(self.total()), parts.iter().map(|(n, v)| format!("{n} {}", money(*v))).collect::<Vec<_>>().join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(len: f32) -> Crossing {
        Crossing { len, bend: 0.0, joined: None, on_deck: false, headroom: None, owned: 1.0, depth: 6.0, ends: [7.0, 7.0], way: RoadKind::Street, hw: 8.0, middle: Vec2::ZERO }
    }

    fn fits(c: &Crossing) -> Vec<BridgeKind> {
        c.offers().into_iter().filter(|o| o.unfit.is_none()).map(|o| o.kind).collect()
    }

    /// Each kind offers itself only for the crossings it can carry.
    #[test]
    fn each_kind_is_offered_for_its_spans_only() {
        use BridgeKind::*;
        assert_eq!(fits(&over(20.0)), [Girder]);
        assert_eq!(fits(&over(60.0)), [Girder, BoxGirder, Truss, DeckArch, TiedArch]);
        assert_eq!(fits(&over(300.0)), [Girder, BoxGirder, Truss, DeckArch, TiedArch, CableStayed, CableStayedTwin]);
        assert_eq!(fits(&over(1000.0)), [Girder, BoxGirder, Truss, DeckArch, TiedArch, CableStayedTwin, Suspension]);
        assert_eq!(fits(&over(4000.0)), [Girder, BoxGirder]);
        // A bend or a junction over the water leaves the plain ones.
        assert_eq!(fits(&Crossing { bend: 12.0, ..over(1000.0) }), [Girder, BoxGirder]);
        assert_eq!(fits(&Crossing { joined: Some(Vec2::ZERO), ..over(1000.0) }), [Girder, BoxGirder]);
        // A way over it stands where trusses, arches and cables would.
        assert_eq!(fits(&Crossing { headroom: Some((8.0, Vec2::ZERO)), ..over(1000.0) }), [Girder, BoxGirder, DeckArch]);
    }

    /// The price grows with length, width, depth and span; the special
    /// kinds cost more than the simple ones; a small girder bridge stays
    /// within a young town's reach ($60,000 to start with).
    #[test]
    fn prices_grow_with_the_crossing_and_the_kind() {
        let price = |c: &Crossing, k| c.price(k, &c.layout(k).expect("fits"));
        let c = over(400.0);
        for k in BridgeKind::ALL.into_iter().filter(|k| c.layout(*k).is_ok()) {
            assert!(price(&over(440.0), k) > price(&c, k), "{k:?} longer");
            assert!(price(&Crossing { hw: 12.0, ..c }, k) > price(&c, k), "{k:?} wider");
            assert!(price(&Crossing { depth: 14.0, ..c }, k) > price(&c, k), "{k:?} deeper");
        }
        // What runs on past the city's land is not the city's to pay.
        assert_eq!(price(&Crossing { owned: 0.25, ..c }, BridgeKind::Truss), price(&c, BridgeKind::Truss) * 0.25);
        let cheapest_special = BridgeKind::ALL.into_iter().filter(|k| !k.simple() && c.layout(*k).is_ok()).map(|k| price(&c, k)).fold(f32::MAX, f32::min);
        assert!(price(&c, BridgeKind::Girder) < price(&c, BridgeKind::BoxGirder) && price(&c, BridgeKind::BoxGirder) < cheapest_special);
        let small = price(&over(60.0), BridgeKind::Girder);
        assert!((2_000.0..9_000.0).contains(&small), "a small girder bridge costs ${small:.0}");
        assert!(price(&over(1000.0), BridgeKind::Suspension) > 20.0 * small);
    }

    /// The supports lie on the crossing, a cable bridge's towers are the
    /// only things beside its main span, and a high kind clears ships where
    /// its length lets it climb.
    #[test]
    fn layouts_stand_where_they_should() {
        for len in [24.0f32, 45.0, 76.0, 130.0, 260.0, 500.0, 950.0, 1700.0] {
            let c = over(len);
            for k in BridgeKind::ALL {
                let Ok(l) = c.layout(k) else { continue };
                assert!(l.piers.iter().chain(&l.towers).all(|s| *s > 0.0 && *s < len), "{k:?} over {len}: {l:?}");
                assert!(l.mains.iter().all(|m| m.0 >= -0.01 && m.1 <= len + 0.01 && m.1 > m.0), "{k:?} over {len}: {l:?}");
                assert!(l.crest * 4.0 / len <= 0.0501, "{k:?} over {len} climbs {}", l.crest * 4.0 / len);
            }
        }
        let c = over(950.0);
        let offer = |k: BridgeKind| c.offers().into_iter().find(|o| o.kind == k).unwrap();
        assert!(offer(BridgeKind::Suspension).room >= 14.2 && offer(BridgeKind::Suspension).ships() == "every ship passes");
        assert!(offer(BridgeKind::Girder).room < 7.0 && offer(BridgeKind::Girder).ships() == "only small boats pass");
        // An arch comes down either side of its crown: the crown clears
        // every mast, the ribs beside it only the ferry's.
        let arch = offer(BridgeKind::DeckArch);
        assert!(arch.room < 14.2 && arch.ships() == "ferries pass, freighters do not", "{:.1} m: {}", arch.room, arch.ships());
        // Level where it meets another, and under what passes over it.
        assert_eq!(Crossing { joined: Some(Vec2::ZERO), ..c }.layout(BridgeKind::BoxGirder).unwrap().crest, 0.0);
        assert_eq!(Crossing { on_deck: true, ..c }.layout(BridgeKind::Suspension).unwrap().crest, 0.0);
        assert_eq!(Crossing { headroom: Some((3.0, Vec2::ZERO)), ..c }.layout(BridgeKind::DeckArch).unwrap().crest, 3.0);
        assert_eq!(Crossing { headroom: Some((30.0, Vec2::ZERO)), ..c }.layout(BridgeKind::BoxGirder), c.layout(BridgeKind::BoxGirder));
        assert_eq!(c.layout(BridgeKind::Suspension).unwrap().widest(950.0).round(), 570.0);
    }

    #[test]
    fn keys_read_back() {
        for k in BridgeKind::ALL {
            assert_eq!(BridgeKind::parse(k.key()), Some(k));
            assert_eq!(BridgeKind::parse(&k.key().replace('_', "-")), Some(k));
        }
        assert_eq!(BridgeKind::parse("nothing"), None);
    }
}
