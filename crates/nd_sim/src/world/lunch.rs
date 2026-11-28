//! [lunch] Meals for people out working (r19-shift's earlier commutes left
//! the employed famished at work while the food sat in the pantry at home;
//! on Harvey's big city 80% of the famished were employed). Breakfast at
//! home before setting off, and a lunch break that really feeds: a bite
//! from a bakery or cafe near work (its stock, its price), else a
//! sandwich from a grocer near work (bought for the household, one eaten
//! there and then), and groceries for an empty pantry at home bought in
//! the lunch hour. Paid and stocked through the market (`World::buy`).

use super::*;

/// How far from work a lunch break reaches (a few minutes each way).
pub const LUNCH_REACH: f32 = 350.0;
/// Below this satiety a worker takes a lunch break.
pub const LUNCH_BELOW: f32 = 0.5;
/// Below this satiety a citizen eats breakfast before leaving home.
pub const BREAKFAST_BELOW: f32 = 0.7;
/// [r19-feat2] A lunch break is taken out at the shop only this close to
/// work (a couple of minutes on foot); further off it is eaten in place.
pub const LUNCH_WALK_REACH: f32 = 200.0;
/// [r19-feat2] No walk out to a shop with this many already out there.
pub const LUNCH_WALK_BUSY: usize = 6;
/// [r19-feat2] Lunch walks only in the lunch hours (11:00-14:59).
pub const LUNCH_WALK_HOURS: std::ops::RangeInclusive<u8> = 11..=14;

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
        // At work and hungry, or with nothing in the pantry at home (the
        // famished are mostly at home with an empty pantry: shopping that
        // the working day left no time for is done in the lunch hour).
        let households = &self.households;
        let hungry: Vec<(CitizenId, BuildingId)> = self
            .citizens
            .iter()
            .filter(|(_, c)| matches!(c.activity, Activity::Working) && c.inside.is_some() && c.inside == c.work)
            .filter(|(_, c)| c.satiety < LUNCH_BELOW || c.household.and_then(|h| households.get(h)).is_some_and(|h| h.groceries < 1.0))
            .map(|(id, c)| (id, c.inside.unwrap()))
            .collect();
        // [r19-feat2] Lunch breaks that ended some other way.
        {
            let citizens = &self.citizens;
            self.economy.market.lunch_out.retain(|(id, b)| citizens.get(*id).is_some_and(|c| c.activity.is_traveling() || matches!(c.activity, Activity::Visiting(x) if x == *b)));
        }
        if hungry.is_empty() {
            return;
        }
        // Who sells a bite now, and where (by 200 m cell).
        let mut sellers: HashMap<(i32, i32), Vec<(BuildingId, Vec2, bool, bool)>> = HashMap::new();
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
            sellers.entry(((p.x / 200.0).floor() as i32, (p.y / 200.0).floor() as i32)).or_default().push((id, p, baked, grocer));
        }
        for (cid, work) in hungry {
            let Some(at) = self.building_entrance(work) else { continue };
            let (cx, cy) = ((at.x / 200.0).floor() as i32, (at.y / 200.0).floor() as i32);
            // The nearest seller within reach (the workplace itself first)
            // passing `ok`; `extra` metres added for grocers when a bite is wanted.
            let pick = |want_bite: bool| -> Option<(BuildingId, bool)> {
                let mut best: Option<(f32, BuildingId, bool)> = None;
                for x in cx - 2..=cx + 2 {
                    for y in cy - 2..=cy + 2 {
                        for &(id, p, baked, grocer) in sellers.get(&(x, y)).into_iter().flatten() {
                            if !want_bite && !grocer {
                                continue;
                            }
                            let d = if id == work { 0.0 } else { p.distance(at) };
                            if d > LUNCH_REACH {
                                continue;
                            }
                            // A bite beats a grocer's sandwich at up to 150 m further.
                            let bite = want_bite && baked;
                            let score = d + if want_bite && !bite { 150.0 } else { 0.0 };
                            if best.is_none_or(|b| score < b.0 || (score == b.0 && id < b.1)) {
                                best = Some((score, id, bite));
                            }
                        }
                    }
                }
                best.map(|(_, id, bite)| (id, bite))
            };
            let before = self.citizens.get(cid).map_or(0.0, |c| c.satiety);
            let hid = self.citizens.get(cid).and_then(|c| c.household);
            if before < LUNCH_BELOW {
                // [r19-fix7] SR2: only what they can pay for (a bite from the
                // pocket, else a grocer's from the household purse); a broke
                // worker skips lunch quietly instead of an hourly "Skint".
                let bite_ok = |(shop, bite): &(BuildingId, bool)| self.can_afford(cid, *shop, if *bite { Resource::BakedGoods } else { Resource::Groceries });
                let lunch = pick(true).filter(bite_ok).or_else(|| pick(false).filter(bite_ok));
                if let Some((shop, bite)) = lunch {
                    if bite {
                        self.buy(cid, shop, Resource::BakedGoods);
                        // [r19-feat2] Paid and eaten as before (the numbers
                        // stay), but out of the door to the shop and back;
                        // only when it fed them (a skint worker who could
                        // not pay walked out again every hour).
                        let fed = self.citizens.get(cid).is_some_and(|c| c.satiety > before);
                        if fed && shop != work {
                            self.go_to_lunch(cid, shop);
                        }
                    } else {
                        self.buy(cid, shop, Resource::Groceries);
                        // One of what was bought for home, eaten there and then.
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
                }
            }
            // The pantry at home empty: groceries from a grocer near work.
            if hid.and_then(|h| self.households.get(h)).is_some_and(|h| h.groceries < 1.0) {
                if let Some((shop, _)) = pick(false).filter(|(shop, _)| self.can_afford(cid, *shop, Resource::Groceries)) {
                    self.buy(cid, shop, Resource::Groceries);
                    if hid.and_then(|h| self.households.get(h)).is_some_and(|h| h.groceries >= 1.0) {
                        self.economy.market.food.today.lunch_shopping += 1;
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

    /// [r19-feat2] Where `id` is out to lunch, if they are.
    pub fn lunch_place(&self, id: CitizenId) -> Option<BuildingId> {
        self.economy.market.lunch_out.iter().find(|(c, _)| *c == id).map(|x| x.1)
    }

    /// [r19-feat2] Off to the bakery or cafe on foot (or by bike), not on
    /// a bus or in the car; a firm's lorry driver stays with the lorry.
    /// Once a day, in the lunch hours, only to a shop close to work
    /// (`LUNCH_WALK_REACH`) and not crowded (`LUNCH_WALK_BUSY`); else the
    /// bite is eaten in place (it is paid and eaten either way).
    pub(in crate::world) fn go_to_lunch(&mut self, id: CitizenId, shop: BuildingId) {
        let m = &self.economy.market;
        if m.lunch_walk_off || !LUNCH_WALK_HOURS.contains(&(self.clock.hour() as u8)) || m.lunch_walked.contains(&id) || self.lunch_place(id).is_some() {
            return;
        }
        if m.lunch_out.iter().filter(|(_, b)| *b == shop).count() >= LUNCH_WALK_BUSY {
            return;
        }
        let Some(work) = self.citizens.get(id).and_then(|c| c.work) else { return };
        let near = match (self.building_entrance(work), self.building_entrance(shop)) {
            (Some(a), Some(b)) => a.distance(b) <= LUNCH_WALK_REACH,
            _ => false,
        };
        if !near || self.economy.crews.drivers.values().any(|d| *d == id) {
            return;
        }
        self.economy.market.lunch_walked.insert(id);
        self.travel_with(id, Some(shop), Purpose::Shop(Resource::BakedGoods), false, true, false);
        if !self.citizens.get(id).is_some_and(|c| c.activity.is_traveling()) {
            return;
        }
        self.economy.market.lunch_out.push((id, shop));
        self.economy.market.food.today.lunch_walks += 1;
        if let Some(n) = self.buildings.get(shop).map(|b| b.name.clone()) {
            self.citizens[id].thought = format!("Lunch at {n}.");
        }
    }

    /// [r19-feat2] Arrived for lunch: a table out front or a place in the
    /// queue at the door (drawn there, not inside), for 10-15 minutes.
    pub(in crate::world) fn sit_down_to_lunch(&mut self, id: CitizenId, shop: BuildingId) {
        let tick = self.clock.tick;
        let at = self.building_entrance(shop);
        let mid = self.buildings.get(shop).and_then(|b| self.lots.get(b.lot)).map(|l| l.center);
        let c = &mut self.citizens[id];
        let h = crate::hash::mix(c.seed, tick);
        if let (Some(e), Some(m)) = (at, mid) {
            let d = (m - e).normalize_or_zero();
            let side = Vec2::new(-d.y, d.x);
            let p = e + d * (1.2 + (h % 5) as f32 * 0.4) + side * (((h >> 8) % 9) as f32 - 4.0) * 0.6;
            c.pos = p;
            c.prev_pos = p;
            if d != Vec2::ZERO {
                c.heading = d.y.atan2(d.x);
                c.prev_heading = c.heading;
            }
        }
        c.activity = Activity::Visiting(shop);
        c.inside = None;
        c.next_decision_tick = tick + 10 + (h >> 16) % 6;
    }

    /// [r19-feat2] Lunch over: back to work (the business still trading),
    /// else free to go. True when they set off.
    pub(in crate::world) fn back_from_lunch(&mut self, id: CitizenId) -> bool {
        let Some(shop) = self.lunch_place(id) else { return false };
        self.economy.market.lunch_out.retain(|(c, _)| *c != id);
        let Some(c) = self.citizens.get(id) else { return false };
        if !matches!(c.activity, Activity::Visiting(b) if b == shop) {
            return false;
        }
        let Some(work) = c.work.filter(|w| self.buildings.get(*w).is_some_and(|b| b.operating() && b.business.as_ref().is_none_or(|z| !z.closed))) else { return false };
        self.travel_with(id, Some(work), Purpose::Work, false, true, false);
        self.citizens.get(id).is_some_and(|c| c.activity.is_traveling())
    }
}
