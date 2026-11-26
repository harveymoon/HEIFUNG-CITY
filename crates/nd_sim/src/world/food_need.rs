//! [r12-hunger] Hunger as demand for food businesses.
//!
//! The market opened grocers by the town's head count (`grocery_jobs_needed`)
//! and every other shop by its takings, so people going hungry asked for
//! nothing: on Harvey's day-80 city 8,000 of 17,000 were hungry while the
//! commercial demand bar read the same as on a fed day. Now each midnight
//! the hungry (gone to bed hungry, or hungry for a day or more) are counted
//! by where they live, on a grid of [`NEED_CELL`] cells, and smoothed over
//! days ([`FoodNeed`]). That reading:
//!
//! - makes a grocer (and a place cooking meals) worth opening while a share
//!   of the town is hungry ([`HUNGER_DEMAND_SHARE`]), whatever the head
//!   count says (`World::kinds_viable_as`);
//! - draws builders to vacant commercial lots where people are hungry, and
//!   the building there opens as a grocer or a place cooking meals
//!   (`World::hunger_business`): a corner store, a diner, a noodle bar;
//! - lets a grocer with bare shelves where people are hungry buy groceries
//!   in at wholesale while its own supplies are on the way (the town-wide
//!   stock said "plenty" while the stock stood in a few shops far off).
//!
//! - in a town built up to the last commercial lot, turns a shut shopfront,
//!   else a gadget shop, bookshop or bike shop losing money (not the only
//!   one of its kind), where people are hungry into a grocer, up to
//!   [`FOOD_RETOOLS_PER_DAY`] a day (`World::daily_food_retool`), and lets
//!   empty shopfronts there sooner and to the kinds that feed people.
//!
//! The hungry also eat out: a grown-up with nothing in the pantry buys a
//! meal where meals are sold (`nd_minds`), so the eateries see the custom.

use super::*;
use serde::{Deserialize, Serialize};

/// Side of a cell of the hunger grid, metres.
pub const NEED_CELL: f32 = 400.0;
/// Hungry residents in a cell (and half its neighbours') for full pull.
pub const HUNGRY_FULL: f32 = 30.0;
/// Fewer hungry than this in a cell's reach is no pull at all (a few
/// people between meals are not a market).
pub const HUNGRY_MIN: f32 = 4.0;
/// Share of the town hungry from which hunger is demand town-wide.
pub const HUNGER_DEMAND_SHARE: f32 = 0.03;
/// How fast the reading follows the day's count (share of today).
pub const NEED_SMOOTHING: f32 = 0.5;
/// A vacant commercial lot under full pull goes up this readily each
/// development round (the land-use demand's own scale is 0.06).
pub const HUNGER_BUILD_CHANCE: f32 = 0.08;
/// Pull from which a new building there opens as a food business.
pub const FOOD_PULL: f32 = 0.25;

/// The hungry by where they live, smoothed over days.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoodNeed {
    /// (cell x, cell y, hungry residents), sorted, cells under 0.5 dropped.
    pub cells: Vec<(i32, i32, f32)>,
    /// Hungry residents at the last count, and their share of the town.
    pub hungry: u32,
    pub share: f32,
    /// Food businesses opened where people were hungry, ever.
    pub opened_total: u32,
}

impl FoodNeed {
    pub fn cell_of(p: Vec2) -> (i32, i32) {
        ((p.x / NEED_CELL).floor() as i32, (p.y / NEED_CELL).floor() as i32)
    }

    fn at(&self, c: (i32, i32)) -> f32 {
        self.cells.binary_search_by(|x| (x.0, x.1).cmp(&c)).map_or(0.0, |i| self.cells[i].2)
    }

    /// Hungry residents within reach of `p`: its cell and half of each of
    /// the eight round it.
    pub fn hungry_near(&self, p: Vec2) -> f32 {
        let (cx, cy) = Self::cell_of(p);
        let mut n = self.at((cx, cy));
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx != 0 || dy != 0 {
                    n += 0.5 * self.at((cx + dx, cy + dy));
                }
            }
        }
        n
    }

    /// How strongly hunger round `p` asks for food, `0..1`.
    pub fn pull(&self, p: Vec2) -> f32 {
        if self.cells.is_empty() {
            return 0.0;
        }
        let n = self.hungry_near(p);
        if n < HUNGRY_MIN {
            return 0.0;
        }
        (n / HUNGRY_FULL).min(1.0)
    }

    /// Blend today's count by cell into the reading.
    pub fn blend(&mut self, today: &BTreeMap<(i32, i32), f32>, hungry: u32, people: u32) {
        let mut all: BTreeMap<(i32, i32), f32> = self.cells.iter().map(|&(x, y, n)| ((x, y), n)).collect();
        for (k, v) in all.iter_mut() {
            *v += (today.get(k).copied().unwrap_or(0.0) - *v) * NEED_SMOOTHING;
        }
        for (k, v) in today {
            all.entry(*k).or_insert(v * NEED_SMOOTHING);
        }
        self.cells = all.into_iter().filter(|(_, n)| *n >= 0.5).map(|((x, y), n)| (x, y, n)).collect();
        self.hungry = hungry;
        self.share = if people > 0 { hungry as f32 / people as f32 } else { 0.0 };
    }

    /// Hunger is demand town-wide.
    pub fn town_hungry(&self) -> bool {
        self.share >= HUNGER_DEMAND_SHARE
    }
}

/// Shops (or shut shopfronts) turned into grocers where people are hungry,
/// at most, a day.
pub const FOOD_RETOOLS_PER_DAY: usize = 2;

/// [r18-hunger] Retools allowed today: [`FOOD_RETOOLS_PER_DAY`], one more
/// for each [`HUNGRY_PER_RETOOL`] hungry at the last count, at most
/// [`FOOD_RETOOLS_MAX`]. Two a day was nothing to a town of 17,000 with
/// 6,500 hungry.
pub fn food_retools_today(hungry: u32) -> usize {
    (FOOD_RETOOLS_PER_DAY + (hungry / HUNGRY_PER_RETOOL) as usize).min(FOOD_RETOOLS_MAX)
}
pub const HUNGRY_PER_RETOOL: u32 = 1000;
pub const FOOD_RETOOLS_MAX: usize = 8;

/// Kinds that feed the hungry: the grocer first, then the places that cook
/// meals over the counter.
pub const FOOD_KINDS: [BusinessKind; 7] = [
    BusinessKind::Grocery,
    BusinessKind::Diner,
    BusinessKind::NoodleBar,
    BusinessKind::StreetFood,
    BusinessKind::PizzaPlace,
    BusinessKind::FastFood,
    BusinessKind::FoodHall,
];

impl World {
    /// Midnight: count the hungry by where they live (home, else where
    /// they are) into the reading.
    pub(super) fn daily_food_need(&mut self) {
        let (today, hungry, people) = self.count_hungry();
        self.food_need.blend(&today, hungry, people);
    }

    /// [r14-photofix] After a load: a save with no reading (one from
    /// before r12-hunger, or saved before its first midnight) counts the
    /// hungry now, in full, instead of reading no hunger until the next
    /// midnight. The photographer loaded Harvey's day-81 save with 6,800
    /// hungry and read `hungry_counted_at_midnight: 0` and no demand for a
    /// whole game day (photo report 2026-11-22, finding 4).
    pub(super) fn food_need_after_load(&mut self) {
        if !self.food_need.cells.is_empty() || self.food_need.hungry > 0 {
            return;
        }
        let (today, hungry, people) = self.count_hungry();
        self.food_need.cells = today.into_iter().filter(|(_, n)| *n >= 0.5).map(|((x, y), n)| (x, y, n)).collect();
        self.food_need.hungry = hungry;
        self.food_need.share = if people > 0 { hungry as f32 / people as f32 } else { 0.0 };
    }

    /// The hungry by the cell they live in (home, else where they are),
    /// how many, and the head count.
    fn count_hungry(&self) -> (BTreeMap<(i32, i32), f32>, u32, u32) {
        let mut today: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        let mut hungry = 0u32;
        for c in self.citizens.values() {
            if c.satiety >= 0.25 && c.hungry_days == 0 {
                continue;
            }
            hungry += 1;
            let at = c.home.and_then(|h| self.buildings.get(h)).and_then(|b| self.lots.get(b.lot)).map_or(c.pos, |l| l.center);
            *today.entry(FoodNeed::cell_of(at)).or_default() += 1.0;
        }
        (today, hungry, self.citizens.len() as u32)
    }

    /// [r12-hunger] How strongly hunger round lot `lot` asks for food.
    pub fn hunger_pull_at(&self, lot: LotId) -> f32 {
        self.lots.get(lot).map_or(0.0, |l| self.food_need.pull(l.center))
    }

    /// [r12-hunger] The business a new building on a commercial lot where
    /// people are hungry opens as: a grocer when the market would carry one
    /// (60%, by the lot's hash), else a place cooking meals it would; a
    /// lot under the nightlife sub-zone takes only the eateries. None when
    /// the lot is not hungry or the market carries none of them.
    pub(super) fn hunger_business(&self, lot_id: LotId, lu: LandUse, jobs: u16) -> Option<BusinessKind> {
        if lu != LandUse::Commercial || self.hunger_pull_at(lot_id) < FOOD_PULL {
            return None;
        }
        let nightlife = self.commercial_sub_set(lot_id) == Some(crate::commercial::CommercialSub::Leisure);
        let menu: Vec<BusinessKind> = FOOD_KINDS.iter().copied().filter(|k| !(nightlife && *k == BusinessKind::Grocery)).collect();
        let viable = self.kinds_viable(&menu, Some(jobs));
        if viable.is_empty() {
            return None;
        }
        let h = crate::hash::mix(slotmap::Key::data(&lot_id).as_ffi(), 0x6E0D_F00D);
        if viable.contains(&BusinessKind::Grocery) && h % 10 < 6 {
            return Some(BusinessKind::Grocery);
        }
        let eat: Vec<BusinessKind> = viable.iter().copied().filter(|k| *k != BusinessKind::Grocery).collect();
        let pick = if eat.is_empty() { &viable } else { &eat };
        Some(pick[(h / 10) as usize % pick.len()])
    }

    /// [r12-hunger] While the town is hungry, turn a shut shopfront (first)
    /// or a non-food shop losing money where people are hungry into a
    /// grocer: a built-up town has no vacant lot for one. The hungriest
    /// first. Returns how many.
    pub(super) fn daily_food_retool(&mut self) -> usize {
        if !self.food_need.town_hungry() {
            return 0;
        }
        let supply = self.pressure_supply();
        let mut picks: Vec<(u8, i64, BuildingId)> = self
            .buildings
            .iter()
            // [r18-hunger] Shops under flats and offices too (tenants): in
            // Harvey's city 9 grocers in 10 are tenants and the commercial
            // land is offices, so with tenants left out only 2 food
            // businesses had ever opened for hunger by day 81.
            .filter(|(_, b)| (b.land_use == LandUse::Commercial || b.is_tenant()) && b.operating() && !b.is_derelict() && b.jobs >= 2 && b.plot.form.is_none_or(|f| !f.is_mall()))
            .filter_map(|(id, b)| {
                let z = b.business.as_ref()?;
                let shop = matches!(z.kind, BusinessKind::GadgetShop | BusinessKind::Bookshop | BusinessKind::BikeShop);
                let rank = if z.closed && (shop || FOOD_KINDS.contains(&z.kind) || matches!(z.kind, BusinessKind::Bakery | BusinessKind::Cafe)) {
                    0
                } else if !z.closed && shop && (z.broke_days > 0 || z.losing_days(5) >= 3) && supply.open[z.kind.index()] > 1 {
                    1
                } else {
                    return None;
                };
                let pull = self.lots.get(b.lot).map_or(0.0, |l| self.food_need.pull(l.center));
                (pull >= FOOD_PULL).then_some((rank, -(self.lots.get(b.lot).map_or(0.0, |l| self.food_need.hungry_near(l.center)) as i64), id))
            })
            .collect();
        picks.sort();
        picks.truncate(food_retools_today(self.food_need.hungry));
        let tick = self.clock.tick;
        for &(_, _, id) in &picks {
            let jobs = self.buildings[id].jobs;
            let (kind, shut) = self.buildings[id].business.as_ref().map(|z| (z.kind, z.closed)).unwrap_or((BusinessKind::Grocery, true));
            let old = format!("{} {}", if shut { "shut" } else { "struggling" }, kind.label());
            self.set_business(id, Some(Business::new(BusinessKind::Grocery, jobs)));
            self.fit_business_name(id);
            if let Some(z) = self.buildings[id].business.as_mut() {
                z.origin = Some(format!("A {old} turned into a grocer: people round here were going hungry."));
            }
            self.food_need.opened_total += 1;
            self.events.push(SimEvent::BuildingChanged(id));
            // A tenant's sign is on its host's front.
            if let Some(host) = self.buildings[id].unit_of {
                self.events.push(SimEvent::BuildingChanged(host));
            }
            let (name, at) = (self.buildings[id].name.clone(), self.building_lot(id).map(|l| l.center).unwrap_or_default());
            self.social.push_news(tick, format!("🏢 A {old} became {name}, a grocer for a hungry neighbourhood."), at, None);
        }
        picks.len()
    }
}

/// [r18-hunger] A home on the hunger map: who lives there and how many of
/// them are hungry now (satiety under [`HUNGRY_NOW`]) or have gone to bed
/// hungry two nights running ([`STARVING_DAYS`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HungerHome {
    pub lot: LotId,
    pub residents: u32,
    pub hungry: u32,
    pub starving: u32,
}

/// [r18-hunger] A place that sells food on the hunger map, and how it
/// stands now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SellerState {
    /// Open, with food on the shelf.
    Stocked,
    /// Open (or due to open) and sold out.
    Empty,
    /// Out of its hours, or shut down.
    Shut,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodSeller {
    pub lot: LotId,
    pub kind: BusinessKind,
    pub state: SellerState,
}

/// [r18-hunger] One district's line on the hunger map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HungerDistrict {
    pub name: String,
    pub residents: u32,
    pub hungry: u32,
    pub starving: u32,
    /// Grocers in the district, and their jobs per 100 residents.
    pub grocers: u32,
    pub grocer_jobs: u32,
}

impl HungerDistrict {
    pub fn share(&self) -> f32 {
        if self.residents == 0 { 0.0 } else { self.hungry as f32 / self.residents as f32 }
    }
    pub fn grocer_jobs_per_100(&self) -> f32 {
        if self.residents == 0 { 0.0 } else { self.grocer_jobs as f32 * 100.0 / self.residents as f32 }
    }
}

/// [r18-hunger] Everything the hunger map layer and its key show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HungerMap {
    pub homes: Vec<HungerHome>,
    pub sellers: Vec<FoodSeller>,
    /// Districts by hungry residents, most first (homes outside any
    /// district under "outside the districts").
    pub districts: Vec<HungerDistrict>,
    pub residents: u32,
    pub hungry: u32,
    pub starving: u32,
    /// Hungry people with no home (on the street, in camps).
    pub hungry_unhoused: u32,
}

/// Satiety under which someone counts as hungry on the map (as the status
/// readout and the alerts count them).
pub const HUNGRY_NOW: f32 = 0.3;
/// Nights in a row gone to bed hungry from which someone is starving
/// (they leave the city at four).
pub const STARVING_DAYS: u8 = 2;

/// Kinds that sell food to take home or eat there: the grocers, bakeries
/// and cafés, and the kitchens cooking meals over the counter.
pub fn sells_food(k: BusinessKind) -> bool {
    matches!(k, BusinessKind::Grocery | BusinessKind::Bakery | BusinessKind::Cafe) || k.cooks_meals()
}

/// [r18-hunger] Kinds that put food on people's plates: the food chain
/// (farms, mills, dairies, slaughterhouses, fish plants; not the drinks
/// makers) and every food seller. The grid powers them first in a
/// shortfall (`World::dispatch_power`).
pub fn feeds_people(k: BusinessKind) -> bool {
    sells_food(k) || (k.is_food() && !matches!(k, BusinessKind::Brewery | BusinessKind::Distillery | BusinessKind::Bottler))
}

impl World {
    /// [r18-hunger] The hunger map now: every home with residents, every
    /// food seller and how it stands this hour, and the districts.
    pub fn hunger_map(&self) -> HungerMap {
        let hour = self.clock.hour() as u8;
        let mut m = HungerMap::default();
        let mut by: BTreeMap<u16, HungerDistrict> = BTreeMap::new();
        let district = |p: Vec2| self.districts.at(p).map(|d| d.id);
        for (_, b) in self.buildings.iter() {
            let Some(l) = self.lots.get(b.lot) else { continue };
            if !b.residents.is_empty() {
                let mut h = HungerHome { lot: b.lot, residents: 0, hungry: 0, starving: 0 };
                for c in b.residents.iter().filter_map(|c| self.citizens.get(*c)) {
                    h.residents += 1;
                    h.hungry += (c.satiety < HUNGRY_NOW) as u32;
                    h.starving += (c.hungry_days >= STARVING_DAYS) as u32;
                }
                let d = by.entry(district(l.center).unwrap_or(0)).or_default();
                d.residents += h.residents;
                d.hungry += h.hungry;
                d.starving += h.starving;
                m.residents += h.residents;
                m.hungry += h.hungry;
                m.starving += h.starving;
                m.homes.push(h);
            }
            let Some(z) = &b.business else { continue };
            if !sells_food(z.kind) || b.construction.is_some() {
                continue;
            }
            if z.kind == BusinessKind::Grocery && !z.closed {
                let d = by.entry(district(l.center).unwrap_or(0)).or_default();
                d.grocers += 1;
                d.grocer_jobs += b.jobs as u32;
            }
            let empty = z.kind.recipe().outputs.iter().all(|(r, _)| z.stock_of(*r) < 1.0);
            let state = if z.closed || !b.operating() || b.is_derelict() || !b.opening_hours().contains(hour) {
                SellerState::Shut
            } else if empty {
                SellerState::Empty
            } else {
                SellerState::Stocked
            };
            m.sellers.push(FoodSeller { lot: b.lot, kind: z.kind, state });
        }
        m.hungry_unhoused = self.citizens.values().filter(|c| c.home.is_none() && c.satiety < HUNGRY_NOW).count() as u32;
        let names: BTreeMap<u16, String> = self.districts.list.iter().map(|d| (d.id, d.name.clone())).collect();
        m.districts = by
            .into_iter()
            .filter(|(_, d)| d.residents > 0)
            .map(|(id, mut d)| {
                d.name = names.get(&id).cloned().unwrap_or_else(|| "outside the districts".to_string());
                d
            })
            .collect();
        m.districts.sort_by(|a, b| b.hungry.cmp(&a.hungry).then(a.name.cmp(&b.name)));
        m
    }
}
