//! [lunch] Meals for people out working (r19-shift's earlier commutes left
//! the employed famished at work while the food sat in the pantry at home;
//! on Harvey's big city 80% of the famished were employed). Breakfast at
//! home before setting off, and a lunch break that really feeds: a bite
//! from a bakery or cafe near work (its stock, its price), else a
//! sandwich from a grocer near work (bought for the household, one eaten
//! there and then). Paid and stocked through the market (`World::buy`).

use super::*;

/// How far from work a lunch break reaches (a few minutes each way).
pub const LUNCH_REACH: f32 = 350.0;
/// Below this satiety a worker takes a lunch break.
pub const LUNCH_BELOW: f32 = 0.5;
/// Below this satiety a citizen eats breakfast before leaving home.
pub const BREAKFAST_BELOW: f32 = 0.7;

impl World {
    /// [lunch] Breakfast: someone leaving home hungry eats from the pantry
    /// first (the hourly meal at home misses whoever leaves within the hour
    /// they wake).
    pub(in crate::world) fn breakfast(&mut self, id: CitizenId) {
        if self.economy.market.lunch_off {
            return;
        }
        let Some(c) = self.citizens.get(id) else { return };
        if c.home.is_none() || c.inside != c.home || c.satiety >= BREAKFAST_BELOW {
            return;
        }
        let Some(hh) = c.household.and_then(|h| self.households.get_mut(h)) else { return };
        if hh.groceries < 1.0 {
            return;
        }
        hh.groceries -= 1.0;
        let left = hh.groceries;
        let c = &mut self.citizens[id];
        c.satiety = (c.satiety + 0.45).min(1.0);
        c.groceries = left;
    }

    /// [lunch] Hourly: everyone at work and hungry takes a lunch break at
    /// the nearest open bakery or cafe with stock within `LUNCH_REACH` of
    /// work (their own workplace first), else a grocer's, and eats.
    pub(in crate::world) fn lunch_breaks(&mut self) {
        crate::prof_scope!("lunch_breaks");
        if self.economy.market.lunch_off {
            return;
        }
        let hour = self.clock.hour() as u8;
        let hungry: Vec<(CitizenId, BuildingId)> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.satiety < LUNCH_BELOW && matches!(c.activity, Activity::Working) && c.inside.is_some() && c.inside == c.work)
            .map(|(id, c)| (id, c.inside.unwrap()))
            .collect();
        if hungry.is_empty() {
            return;
        }
        // Who sells a bite now, and where (by 200 m cell).
        let mut sellers: HashMap<(i32, i32), Vec<(BuildingId, Vec2, bool)>> = HashMap::new();
        for (id, b) in &self.buildings {
            let Some(bz) = &b.business else { continue };
            if !b.operating() || bz.closed || !b.serves_at(hour) {
                continue;
            }
            let baked = bz.sells(Resource::BakedGoods) && bz.stock_of(Resource::BakedGoods) >= 1.0;
            let grocer = bz.sells(Resource::Groceries) && bz.stock_of(Resource::Groceries) >= 2.0;
            if !(baked || grocer) {
                continue;
            }
            let Some(p) = self.building_entrance(id) else { continue };
            sellers.entry(((p.x / 200.0).floor() as i32, (p.y / 200.0).floor() as i32)).or_default().push((id, p, baked));
        }
        for (cid, work) in hungry {
            let Some(at) = self.building_entrance(work) else { continue };
            let (cx, cy) = ((at.x / 200.0).floor() as i32, (at.y / 200.0).floor() as i32);
            let mut best: Option<(f32, BuildingId, bool)> = None;
            for x in cx - 2..=cx + 2 {
                for y in cy - 2..=cy + 2 {
                    for &(id, p, baked) in sellers.get(&(x, y)).into_iter().flatten() {
                        let d = if id == work { 0.0 } else { p.distance(at) };
                        if d > LUNCH_REACH {
                            continue;
                        }
                        // A bite beats a grocer's sandwich at up to 150 m further.
                        let score = d + if baked { 0.0 } else { 150.0 };
                        if best.is_none_or(|b| score < b.0 || (score == b.0 && id < b.1)) {
                            best = Some((score, id, baked));
                        }
                    }
                }
            }
            let Some((_, shop, baked)) = best else { continue };
            let before = self.citizens.get(cid).map_or(0.0, |c| c.satiety);
            if baked {
                self.buy(cid, shop, Resource::BakedGoods);
            } else {
                self.buy(cid, shop, Resource::Groceries);
                // One of what was bought for home, eaten there and then.
                let hid = self.citizens.get(cid).and_then(|c| c.household);
                if let Some(hh) = hid.and_then(|h| self.households.get_mut(h)) {
                    if hh.groceries >= 1.0 {
                        hh.groceries -= 1.0;
                        let left = hh.groceries;
                        let c = &mut self.citizens[cid];
                        c.satiety = (c.satiety + 0.45).min(1.0);
                        c.groceries = left;
                    }
                }
            }
            if let Some(c) = self.citizens.get_mut(cid) {
                if c.satiety > before {
                    self.economy.market.food.today.lunches += 1;
                    if c.thought.is_empty() || before < 0.3 {
                        c.thought = "Lunch break. Needed that.".to_string();
                    }
                }
            }
        }
    }
}
