//! [r46-estates] Housing estates: one developer, one design, many buildings
//! (Harvey 2026-12-21, of China: "developers buy a handful of plots and make
//! the same exact looking building a bunch of times").
//!
//! A developer takes a piece of a block, lays it out anew as equal plots and
//! puts up the same building on every one of them, a few at a time. The
//! facts are here: which districts build so and how much of their ground
//! estates may hold ([`custom`], [`CITY_SHARE`], [`going_up`],
//! [`SAME_DESIGN_M`]), the plans ([`BlockPlan`]), how a piece of a block is
//! laid out ([`layout`]), the names ([`names`]) and the record of an estate
//! ([`HousingEstate`]). The developer's side is `world/housing/`;
//! `nd_procgen` `buildings/housing/` draws the blocks.
//!
//! (`estate.rs` and `world/estate/` are the land market.)

pub mod layout;
pub mod names;

use crate::buildings::{BuildingId, Tier};
use crate::citizens::HouseholdId;
use crate::districts::Look;
use crate::estate::OwnerId;
use crate::zoning::SIDEWALK;
use glam::Vec2;
use layout::Fit;
use serde::{Deserialize, Serialize};
use slotmap::new_key_type;

new_key_type! {
    /// A housing estate.
    pub struct HousingId;
}

// ── the limits ───────────────────────────────────────────────────────────────

/// Blocks in an estate (Harvey: "4-12 feels right").
pub const MIN_BLOCKS: usize = 4;
pub const MAX_BLOCKS: usize = 12;
/// Estates hold at most this share of a city's plots, finished or not
/// (Harvey: "make sure it doesn't overwhelm all parcels on the city").
pub const CITY_SHARE: f32 = 0.10;
/// Floor area of a shop in the row at a block's foot, m2.
pub const SHOP_M2: f32 = 48.0;
/// None within this many meters of another of the same plan.
pub const SAME_DESIGN_M: f32 = 300.0;

/// What a district's architecture makes of estates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Custom {
    /// Share of the plots of such a district they may hold.
    pub share: f32,
    /// The plans its developers build, the likelier first.
    pub plans: &'static [BlockPlan],
    /// Share of its estates whose buildings are all the very same; in the
    /// rest every house has small changes of its own.
    pub same: f32,
}

/// Where estates are built (Harvey 2026-12-21: "definitely the chinese
/// feeling ones"; an American suburb "a little bit of variation", though
/// "some communities have every house the same"; "i just dont see this in
/// NYC in the same way"). `None`: nobody builds one there.
pub fn custom(look: Option<Look>) -> Option<Custom> {
    let c = |share: f32, plans: &'static [BlockPlan], same: f32| Some(Custom { share, plans, same });
    match look? {
        Look::Kowloon => c(0.25, &[BlockPlan::Tower, BlockPlan::Slab], 1.0),
        Look::Lantern => c(0.25, &[BlockPlan::Walkup], 1.0),
        // Luxury towers come in sets too, but each block of these streets
        // wants to be noticed: fewer.
        Look::SkylineLuxe => c(0.12, &[BlockPlan::Luxe], 1.0),
        Look::Suburban | Look::Garden => c(0.25, &[BlockPlan::House], 0.25),
        Look::Empire
        | Look::Historic
        | Look::Eco
        | Look::NeonStrip
        | Look::TechCampus
        | Look::NightMarket
        | Look::Tourist
        | Look::Capsule
        | Look::BrickSteel
        | Look::HarbourPastel
        | Look::SolarpunkGreen
        | Look::GlassCampus
        | Look::Patchwork => None,
    }
}

/// Estates that may be going up at once in a town of `people`: one in a
/// small town, two or three in a big city.
pub fn going_up(people: usize) -> usize {
    match people {
        0..9_000 => 1,
        9_000..25_000 => 2,
        _ => 3,
    }
}

// ── designs ──────────────────────────────────────────────────────────────────

/// The shape of an estate's building.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockPlan {
    /// A slim tower, a middle bay between two wings: Hong Kong's cross plan.
    Tower,
    /// A long slab of apartments off a corridor.
    Slab,
    /// A long walk-up of five to seven floors, a stair to every pair of
    /// apartments.
    Walkup,
    /// A luxury tower in glass and pale stone.
    Luxe,
    /// A detached house.
    House,
}

impl BlockPlan {
    pub const ALL: [BlockPlan; 5] = [BlockPlan::Tower, BlockPlan::Slab, BlockPlan::Walkup, BlockPlan::Luxe, BlockPlan::House];

    /// The room one building needs on its plot.
    pub fn fit(self) -> Fit {
        let f = |w: f32, d: f32, setback: f32, gap: (f32, f32), rear: f32| Fit { half: Vec2::new(w, d) * 0.5, setback, gap, rear };
        match self {
            BlockPlan::Tower => f(23.0, 17.0, 8.5, (6.0, 16.0), 6.0),
            BlockPlan::Slab => f(36.0, 13.0, 8.5, (6.0, 16.0), 6.0),
            BlockPlan::Walkup => f(27.0, 10.5, 4.5, (3.6, 12.0), 4.5),
            BlockPlan::Luxe => f(24.0, 22.0, 9.5, (9.0, 22.0), 7.0),
            BlockPlan::House => f(9.6, 9.4, 6.0, (2.4, 9.0), 6.0),
        }
    }

    /// Floors such a building goes to on land of `want` (0 cheap and quiet,
    /// 1 expensive and busy).
    pub fn floors(self, want: f32) -> u8 {
        let (lo, hi) = match self {
            BlockPlan::Tower => (9.0, 34.0),
            BlockPlan::Slab => (8.0, 20.0),
            BlockPlan::Walkup => (5.0, 7.0),
            BlockPlan::Luxe => (16.0, 42.0),
            BlockPlan::House => (2.0, 2.0),
        };
        (lo + (hi - lo) * want.clamp(0.0, 1.0)).round() as u8
    }

    /// Share of its outline's box a floor covers (the wings stand back from
    /// the middle bay).
    pub fn cover(self) -> f32 {
        match self {
            BlockPlan::Tower => 0.86,
            BlockPlan::Luxe => 0.92,
            _ => 1.0,
        }
    }

    /// Shops in the row at the foot of a building on the gate's street.
    pub fn shops(self) -> u8 {
        match self {
            BlockPlan::Tower | BlockPlan::Luxe | BlockPlan::Walkup => 4,
            BlockPlan::Slab => 6,
            BlockPlan::House => 0,
        }
    }

    /// One household's own.
    pub fn is_house(self) -> bool {
        self == BlockPlan::House
    }

    /// What its buildings are called: "block 7 of 12", "house 3 of 8".
    pub fn unit(self) -> &'static str {
        if self.is_house() { "house" } else { "block" }
    }

    /// "7 blocks", "1 house".
    pub fn count(self, n: usize) -> String {
        format!("{n} {}{}", self.unit(), if n == 1 { "" } else { "s" })
    }
}

/// The one design every block of an estate is built to. Everything about how
/// a block looks but its number, its lit windows, its laundry, its wear and
/// its shops comes from here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    /// Shape, colors, windows and roof are all drawn from this seed.
    pub seed: u64,
    pub plan: BlockPlan,
    pub look: Option<Look>,
    pub tier: Tier,
    pub floors: u8,
    /// Half the building's width along the street and its depth, m.
    pub half: Vec2,
    /// Every building the very same; else each has small changes of its own
    /// (mirrored, another color, another porch).
    pub same: bool,
}

impl Design {
    /// Gross floor area of one floor, m2.
    pub fn floor_m2(&self) -> f32 {
        self.half.x * self.half.y * 4.0 * self.plan.cover()
    }

    /// Homes in one of its buildings.
    pub fn homes(&self) -> u16 {
        if self.plan.is_house() { self.floors as u16 * crate::buildings::split_homes(self.tier, 0) } else { block_homes(self.floor_m2(), self.floors, self.tier) }
    }
}

/// Homes in an estate's block of `floors` floors of `floor_m2` each: whole
/// apartments, as many on every floor but the ground floor (the lobby, the
/// mail boxes, the bike room).
pub fn block_homes(floor_m2: f32, floors: u8, tier: Tier) -> u16 {
    let each = (floor_m2 / crate::posts::apartment_m2(tier)).floor().max(2.0);
    (each * floors.saturating_sub(1).max(1) as f32) as u16
}

// ── the record ───────────────────────────────────────────────────────────────

/// How an estate is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HousingState {
    /// The developer is buying the ground and pulling down what stood there.
    #[default]
    Clearing,
    /// Homes are being sold off the plan until there is money for the next
    /// phase.
    Selling,
    /// A phase of it goes up, homes selling meanwhile.
    Building,
    /// Sales dried up and the money ran out: the site stands still.
    Stopped,
    /// Every block stands.
    Finished,
}

impl HousingState {
    pub fn key(self) -> &'static str {
        match self {
            HousingState::Clearing => "clearing",
            HousingState::Selling => "selling",
            HousingState::Building => "building",
            HousingState::Stopped => "stopped",
            HousingState::Finished => "finished",
        }
    }
}

/// One building of an estate and its plot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Its building; `None` until the ground is laid out, or once it is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub building: Option<BuildingId>,
    /// Where the middle of the building stands, and the way it faces.
    pub at: Vec2,
    pub facing: Vec2,
    /// The plot it gets, until the ground is laid out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plot: Vec<Vec2>,
    /// The phase it goes up in, from 0.
    pub phase: u8,
    /// Quarters of what it costs that are paid for.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub paid: u8,
}

/// The money of an estate: homes are sold before they are built, and that
/// pays for the next phase (`world/housing/money.rs`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sales {
    /// In its account now (the mirror of `Account::Housing`), $.
    pub money: f64,
    /// What the ground cost, $.
    pub ground: f64,
    /// Owed to the bank, and to the city that paid to have it finished, $.
    pub loan: f64,
    pub city: f64,
    /// What a home is offered for, $.
    pub price: f32,
    /// Homes sold, and the part of the next one.
    pub sold: u32,
    pub part: f32,
    /// Homes sold a day lately.
    pub pace: f32,
    /// Families of the town who have paid and wait for the keys.
    pub buyers: Vec<HouseholdId>,
    /// Since this day a load of materials could not be paid for.
    pub short_since: Option<u32>,
    /// The day the site stopped last, and how often it did.
    pub stopped_day: u32,
    pub stops: u8,
}

/// A housing estate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HousingEstate {
    pub name: String,
    /// Who builds it (`EstateMarket::owners`), and the firm's name (the
    /// record outlives the firm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer: Option<OwnerId>,
    pub firm: String,
    /// The firm that began it, once another took it over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    pub design: Design,
    #[serde(default)]
    pub state: HousingState,
    /// Numbered in order: block 1 first.
    pub blocks: Vec<Block>,
    /// The ground it takes, one outline.
    pub site: Vec<Vec2>,
    /// The path through the shared garden, end to end, and the gate: on the
    /// street's edge and the end of its path in the garden.
    pub walk: [Vec2; 2],
    pub gate: [Vec2; 2],
    /// The phase going up, or to go up next.
    #[serde(default)]
    pub phase: u8,
    pub started_day: u32,
    #[serde(default)]
    pub finished_day: u32,
    #[serde(default)]
    pub sales: Sales,
}

impl HousingEstate {
    pub fn phases(&self) -> u8 {
        self.blocks.iter().map(|b| b.phase + 1).max().unwrap_or(0)
    }

    /// "block 7 of 12".
    pub fn block_label(&self, no: u8) -> String {
        format!("{} {no} of {}", self.design.plan.unit(), self.blocks.len())
    }

    /// Its homes, all blocks together.
    pub fn homes(&self) -> u32 {
        self.design.homes() as u32 * self.blocks.len() as u32
    }

    /// The blocks that stand, go up or are to go up, once the ground is laid
    /// out: not one that burned down, or that a road or the bulldozer took.
    pub fn blocks_left(&self) -> usize {
        self.blocks.iter().filter(|b| b.building.is_some()).count()
    }

    /// The homes of those blocks.
    pub fn homes_left(&self) -> u32 {
        self.design.homes() as u32 * self.blocks_left() as u32
    }

    /// The middle of its buildings.
    pub fn center(&self) -> Vec2 {
        self.blocks.iter().map(|b| b.at).sum::<Vec2>() / self.blocks.len().max(1) as f32
    }

    /// Is block `b` in the row on the gate's street (else in the one across
    /// the garden, on the street behind)?
    pub fn in_front(&self, b: &Block) -> bool {
        self.design.plan.is_house() || (b.at - self.walk[0]).dot(b.facing) > 0.0
    }

    /// The way from block `b` to its own street.
    pub fn outlook(&self, b: &Block) -> Vec2 {
        if self.in_front(b) { b.facing } else { -b.facing }
    }

    /// The block whose plot the gate stands on (its index): in the front row,
    /// beside the drive.
    pub fn gatekeeper(&self) -> Option<usize> {
        let off = |i: usize| (self.gate[0] - self.blocks[i].at).dot(self.blocks[i].facing.perp());
        (0..self.blocks.len()).filter(|&i| self.in_front(&self.blocks[i]) && off(i) > 0.0).min_by(|&i, &k| off(i).total_cmp(&off(k)))
    }

    /// Its gate: put up with the first phase, whatever still goes up beside
    /// it, and gone with the block that keeps it. A row of houses has none.
    pub fn gateway(&self) -> Option<Gate> {
        let first = self.phase > 0 || self.state == HousingState::Finished;
        let keeper = &self.blocks[self.gatekeeper().filter(|_| first && !self.design.plan.is_house())?];
        keeper.building.map(|_| Gate { at: self.gate[0], out: keeper.facing })
    }

    /// The ways over its garden ([`garden_ways`]). A row of houses has none.
    pub fn ways(&self) -> Vec<crate::landscape::LevelWay> {
        if self.design.plan.is_house() {
            return Vec::new();
        }
        garden_ways(self.walk, self.gate)
    }
}

/// The gate of an estate: the middle of its opening ([`layout::GATE`] to
/// either side), on the street's edge, and the way out over the sidewalk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub at: Vec2,
    pub out: Vec2,
}

impl Gate {
    /// The middle of the sidewalk along the opening, from side to side.
    pub fn apron(&self) -> [Vec2; 2] {
        let (mid, side) = (self.at + self.out * (SIDEWALK * 0.5), self.out.perp() * layout::GATE);
        [mid - side, mid + side]
    }

    /// Would a car at the curb, its middle at `pos` and its ends `half` m
    /// from there, stand across the way in?
    pub fn blocked_by(&self, pos: Vec2, half: f32) -> bool {
        let d = pos - self.at;
        let out = d.dot(self.out);
        d.dot(self.out.perp()).abs() < layout::GATE + half && out > 0.0 && out < 2.0 * SIDEWALK
    }
}

/// The ways over an estate's garden, level from side to side: its path from
/// end to end, and the drive in through the gate.
pub fn garden_ways(walk: [Vec2; 2], gate: [Vec2; 2]) -> Vec<crate::landscape::LevelWay> {
    let way = |ends, half| crate::landscape::LevelWay { ends, half };
    vec![way(walk, layout::WALK), way(gate, layout::DRIVE)]
}

/// Which estate a building is a block of (`estate::Plot::housing`), its
/// number there, from 1, and how many shops stand in the row at its foot, on
/// the street the gate is on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HousingPlot {
    pub estate: HousingId,
    pub no: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shops: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// What became of the city's estates, since the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HousingLog {
    pub started: u32,
    pub finished: u32,
    /// Sites that ran out of money, and those that went on after all.
    pub stopped: u32,
    pub resumed: u32,
    /// Taken over by another developer, finished by the city, pulled down.
    pub taken_over: u32,
    pub city_finished: u32,
    pub pulled_down: u32,
    /// Finished, and still dark ten days later.
    pub empty: u32,
}

impl HousingLog {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The phase each of `n` blocks goes up in: two to four at a time, so
/// finished towers stand beside the same towers going up.
pub fn phases(n: usize) -> Vec<u8> {
    let count = match n {
        0..=5 => 2,
        6..=9 => 3,
        _ => 4,
    }
    .min(n.max(1));
    (0..n).map(|i| (i * count / n) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estates_are_for_the_districts_harvey_named() {
        for l in [Look::Kowloon, Look::Lantern, Look::SkylineLuxe, Look::Suburban, Look::Garden] {
            assert!(custom(Some(l)).is_some(), "{l:?}");
        }
        for l in [Look::Empire, Look::Historic, Look::NeonStrip, Look::Patchwork, Look::Capsule] {
            assert!(custom(Some(l)).is_none(), "{l:?}");
        }
        assert!(custom(None).is_none(), "the plain city");
        // In the Chinese looks every block is the same; a suburb mostly not.
        assert_eq!(custom(Some(Look::Kowloon)).unwrap().same, 1.0);
        let s = custom(Some(Look::Suburban)).unwrap().same;
        assert!(s > 0.0 && s < 0.5);
        assert_eq!((going_up(800), going_up(12_000), going_up(40_000)), (1, 2, 3));
    }

    #[test]
    fn a_few_blocks_go_up_at_a_time() {
        for n in MIN_BLOCKS..=MAX_BLOCKS {
            let p = phases(n);
            let last = *p.last().unwrap();
            assert!(last >= 1, "{n}: finished towers beside rising ones");
            for k in 0..=last {
                let c = p.iter().filter(|x| **x == k).count();
                assert!((2..=4).contains(&c), "{n} blocks: {c} in phase {k}");
            }
            assert!(p.windows(2).all(|w| w[0] <= w[1]));
        }
    }

    #[test]
    fn a_tower_holds_what_its_floors_do() {
        let d = Design { seed: 1, plan: BlockPlan::Tower, look: Some(Look::Kowloon), tier: Tier::Low, floors: 21, half: BlockPlan::Tower.fit().half, same: true };
        // 340 m2 a floor: seven small apartments, as in Hong Kong.
        assert_eq!(d.homes(), 140);
        // A house holds what any house of its size does.
        let h = Design { plan: BlockPlan::House, floors: 2, tier: Tier::Mid, half: BlockPlan::House.fit().half, ..d };
        assert_eq!(h.homes(), 2 * crate::buildings::split_homes(Tier::Mid, 0));
    }
}
