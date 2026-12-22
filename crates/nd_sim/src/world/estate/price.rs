//! [r37-econ] (audit item 3) What land and buildings cost: the one price
//! rule. The land at its value, the structure by tier, a building's sale
//! price, a rebuild's worth and a plot's price all come from here; every
//! buyer (towers, HQs, megablocks, malls, densify, land assembly, car parks,
//! corp land buys, back lots) calls these.

use super::*;

/// Land of `area` m² at land value `value`: 25 a m² plus 400 per unit of
/// value (no less than nothing).
pub(in crate::world) fn land_worth(area: f32, value: f32) -> f64 {
    area as f64 * (25.0 + 400.0 * value.max(0.0) as f64)
}

/// A home or a job's worth of structure, new, at `tier`.
pub(in crate::world) fn unit_worth(tier: Tier) -> f64 {
    match tier {
        Tier::Low => 15_000.0,
        Tier::Mid => 40_000.0,
        Tier::High => 120_000.0,
    }
}

/// What a mansion adds to its price.
fn grand(b: &Building) -> f64 {
    match b.plot.form {
        Some(Form::Mansion) => 3.0,
        Some(Form::McMansion) => 1.6,
        _ => 1.0,
    }
}

/// [r42-hkbugs] "12 households (31 people) must move".
pub(in crate::world) fn must_move(households: usize, people: usize) -> String {
    let s = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!("{} ({}) must move", s(households, "household", "households"), s(people, "person", "people"))
}

/// [r42-hkbugs] A building the city buys out: whose it is and what they are
/// paid (`World::buy_outs_owed`).
pub(in crate::world) struct BuyOut {
    building: BuildingId,
    owner: Option<crate::estate::OwnerId>,
    name: String,
    price: f64,
}

impl World {
    /// [review] What `plots` cost together, each at `plot_price`.
    /// [r37-econ] (audit item 3) A vacant plot costs its land, to every
    /// buyer (it was free to a tower, HQ, megablock, mall or densify buyer
    /// and dear to land assembly, a car park or a corp land buy).
    pub(in crate::world) fn plots_price(&self, plots: &[LotId]) -> f64 {
        plots.iter().map(|l| self.plot_price(*l)).sum()
    }

    /// [r18-parking] What a plot costs to buy: what stands on it, or its
    /// land when empty.
    pub(in crate::world) fn plot_price(&self, lot: LotId) -> f64 {
        match self.lots.get(lot).and_then(|l| l.building) {
            Some(b) => self.sale_price(b),
            None => self.land_price(lot),
        }
    }

    /// [land-assembly] What an empty plot sells for: its land at its value
    /// (the land term of `sale_price`).
    pub fn land_price(&self, lot: LotId) -> f64 {
        let Some(l) = self.lots.get(lot) else { return 0.0 };
        land_worth(l.area(), self.lot_value(lot))
    }

    /// What it would take to buy a building and its plots: the land at its
    /// value, the structure by size, tier and condition, and a business's
    /// goodwill (a year of its recent profit). Every owner has one.
    pub fn sale_price(&self, bid: BuildingId) -> f64 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        let goodwill = b.business().map_or(0.0, |z| {
            let n = z.books.len().max(1) as f64;
            let profit: f64 = z.books.iter().map(|d| (d.revenue - d.spend) as f64).sum::<f64>() / n;
            (profit * 365.0).max(0.0)
        });
        ((Self::property_worth(b, self.plot_area(bid)) + goodwill) * grand(b)).round()
    }

    /// The land and the structure of `b` on `area` m² (`sale_price` less a
    /// business's goodwill).
    fn property_worth(b: &Building, area: f32) -> f64 {
        let (homes, jobs) = b.planned_capacity();
        // [r42-density] The building's size, not how full its floors are.
        let jobs = if b.operating() { jobs.min(b.posts_as_opened().saturating_add(b.back_jobs)) } else { jobs };
        let structure = (homes as f64 + jobs as f64) * unit_worth(b.tier) * (0.4 + 0.6 * b.condition as f64);
        land_worth(area, b.land_value) + structure
    }

    /// [r42-hkbugs] (B6, B11) What taking `bid` costs the treasury: the one
    /// price of a buy-out, for the road plan's list, the placement check and
    /// what is charged (`pay_buy_outs`).
    ///
    /// The owner is paid for the land and the structure; a business takes
    /// its trade along to a new place (`pack_business`), so no goodwill.
    /// The city puts down the share every buyer in town does
    /// (`land_assembly::LAND_DEPOSIT`) and the bank out of town carries the
    /// rest. Its own ground (a park, a city building) and a building already
    /// coming down cost nothing, nor does a tenant: its landlord is paid.
    pub fn buy_out_price(&self, bid: BuildingId) -> f64 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        if b.land_use == LandUse::Park || b.is_city_structure() || b.is_tenant() || b.demolition.is_some() {
            return 0.0;
        }
        (Self::property_worth(b, self.plot_area(bid)) * grand(b) * crate::world::land_assembly::LAND_DEPOSIT).round()
    }

    /// What buying out `taken` costs together.
    pub fn buy_outs_cost(&self, taken: &[BuildingId]) -> f64 {
        taken.iter().map(|b| self.buy_out_price(*b)).sum::<f64>() + 0.0 // sum of nothing is -0.0
    }

    /// What the city owes for `taken` and to whom, worked out while they
    /// still stand on their own ground (joining plots and laying roads cut
    /// it afresh), for `pay_buy_outs`.
    pub(in crate::world) fn buy_outs_owed(&self, taken: &[BuildingId]) -> Vec<BuyOut> {
        taken.iter().filter_map(|&building| self.buildings.get(building).map(|b| BuyOut { building, owner: b.plot.owner, name: b.name.clone(), price: self.buy_out_price(building) })).filter(|x| x.price > 0.0).collect()
    }

    /// The treasury pays `owed`: each to the building's owner, with the
    /// bank's share on top, or out of town when it has none on record. Only
    /// what the player was shown is ever paid here: the plan's list on
    /// implementing (`accept_trial`), a placement's on placing
    /// (`take_over_lot`). A rebuild charges nothing of its own, so a load,
    /// bought land or a dock's stub never does.
    pub(in crate::world) fn pay_buy_outs(&mut self, owed: Vec<BuyOut>) {
        for BuyOut { building, owner, name, price } in owed {
            if let Some(b) = self.buildings.get_mut(building) {
                b.plot.owner = None;
            }
            let to = match owner.and_then(|o| Some((o, self.estate.owners.get_mut(o)?))) {
                Some((o, x)) => {
                    let worth = price / crate::world::land_assembly::LAND_DEPOSIT;
                    x.properties.retain(|p| *p != building);
                    x.earned += worth;
                    let to = self.owner_account(o);
                    self.transfer64(Account::Outside, to, worth - price, Kind::PropertySale);
                    to
                }
                None => Account::Outside,
            };
            self.city_pays(to, Flow::BuyOuts, price as f32, Some(Item::Named(name)));
        }
    }

    /// Of `under`, the buildings the city has to buy out: not its own, nor
    /// one already coming down, nor a tenant of one. Each once, however
    /// many plots it stands on.
    fn bought_out(&self, under: impl IntoIterator<Item = BuildingId>) -> Vec<BuildingId> {
        let mut out: Vec<BuildingId> = Vec::new();
        for b in under {
            if self.buildings.get(b).is_some_and(|x| !x.is_city_structure() && !x.is_tenant() && x.demolition.is_none()) && !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    /// The buildings something of the city's on `lots` takes: a placement, a
    /// depot, the stations of a cable line.
    pub fn buy_outs_on(&self, lots: impl IntoIterator<Item = LotId>) -> Vec<BuildingId> {
        self.bought_out(lots.into_iter().filter_map(|l| self.lots.get(l)?.building))
    }

    /// The buildings a placement on `site` takes, and what they cost to buy
    /// out together.
    pub fn site_buy_outs(&self, site: &crate::world::PlacementSite) -> (Vec<BuildingId>, f64) {
        let taken = self.buy_outs_on(site.lot.iter().chain(&site.joined).copied());
        let cost = self.buy_outs_cost(&taken);
        (taken, cost)
    }

    /// Households and people living in `taken`.
    pub fn living_in(&self, taken: &[BuildingId]) -> (usize, usize) {
        taken.iter().filter_map(|b| self.buildings.get(*b)).fold((0, 0), |(h, p), b| (h + b.households.len(), p + b.residents.len()))
    }

    /// The grown buildings on `footprint` that a dock, station, airport or
    /// base put down there buys out.
    pub fn buy_outs_under(&self, footprint: &[Vec2]) -> Vec<BuildingId> {
        self.bought_out(self.buildings_under(footprint).into_iter().map(|x| x.0))
    }

    /// What airport `a` buys out: the buildings on its site and, placed with
    /// `clear`, those rising through its approaches (`airport_takes`).
    pub fn airport_buy_outs(&self, a: &crate::airport::Airport, clear: bool) -> Vec<BuildingId> {
        self.bought_out(self.airport_takes(a, clear).into_iter().map(|x| x.0))
    }

    /// [r42-hkbugs] (B13) What putting something down on `site` takes, for
    /// the placement check and the preview (`takes_line`).
    pub fn site_takes(&self, site: &crate::world::PlacementSite) -> Option<String> {
        self.takes_line(&self.site_buy_outs(site).0)
    }

    /// "buys out Marrow Terrace for $27k: 12 households (31 people) must
    /// move". None when `taken` is empty.
    pub fn takes_line(&self, taken: &[BuildingId]) -> Option<String> {
        let first = self.buildings.get(*taken.first()?)?.name.clone();
        let what = if taken.len() == 1 { first } else { format!("{} buildings", taken.len()) };
        let cost = self.buy_outs_cost(taken);
        let (households, people) = self.living_in(taken);
        let moves = if people == 0 { "nobody lives there".to_string() } else { must_move(households, people) };
        Some(format!("buys out {what} for {}: {moves}", crate::fmt::money(cost)))
    }

    /// [r42-hkbugs] (B11) Why the treasury cannot pay for `what` at `cost`
    /// and for buying out `taken`: the one refusal of every placement. None
    /// when it can.
    pub(in crate::world) fn cannot_pay(&self, what: &str, cost: f32, taken: &[BuildingId]) -> Option<String> {
        let (has, buy_out) = (self.economy.treasury, self.buy_outs_cost(taken) as f32);
        let what = crate::names::a(what);
        if has < cost {
            return Some(format!("the treasury has {has:.0}; {what} costs {cost:.0}"));
        }
        (has < cost + buy_out).then(|| format!("the treasury has {has:.0}; {what} costs {cost:.0} and buying out what stands there {buy_out:.0}"))
    }

    /// What `bid` would be worth rebuilt at `tier` and `floors`: its land
    /// and the new structure, before any business makes it its own.
    pub(in crate::world) fn value_of_new(&self, bid: BuildingId, tier: Tier, floors: u8) -> f64 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        let mut n = b.clone();
        n.tier = tier;
        n.floors = floors;
        n.construction = None;
        n.demolition = None;
        n.condition = 1.0;
        n.put_business(None);
        n.recompute_capacity();
        Self::worth_new(self.plot_area(bid), b.land_value, &n)
    }

    /// The worth of building `n` (already refitted) new on `area` m² at land
    /// value `value`: the land and its homes and jobs at its tier.
    pub(in crate::world) fn worth_new(area: f32, value: f32, n: &Building) -> f64 {
        land_worth(area, value) + (n.homes as f64 + n.jobs as f64) * unit_worth(n.tier)
    }

    /// The area of every plot under `bid`, m².
    pub(in crate::world) fn plot_area(&self, bid: BuildingId) -> f32 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        b.plot.lots(b.lot).iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::test_util::{built, rect};

    /// [r37-econ] (audit item 3) One price rule: an empty plot's price is its
    /// land; a built plot's is its building's sale price, whose land term is
    /// the same rule; a rebuild's worth is that land plus the new structure.
    #[test]
    fn one_price_rule_for_land_and_buildings() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_zone(rect(-200.0, 8.0, 160.0, 60.0), LandUse::Residential);
        let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential).map(|(id, _)| id).collect();
        assert!(lots.len() >= 2);
        let (empty, full) = (lots[0], lots[1]);
        let bid = built(&mut w, full).expect("a building");
        let l = &w.lots[empty];
        assert_eq!(w.land_price(empty), land_worth(l.area(), w.lot_value(empty)));
        assert_eq!(w.plot_price(empty), w.land_price(empty), "an empty plot costs its land");
        assert_eq!(w.plot_price(full), w.sale_price(bid), "a built one what stands on it");
        let b = w.buildings[bid].clone();
        assert!(w.sale_price(bid) >= land_worth(w.lots[full].area(), b.land_value).round());
        let new = w.value_of_new(bid, Tier::Mid, b.floors);
        assert!(new > land_worth(w.lots[full].area(), b.land_value), "land plus a structure");
        assert!(unit_worth(Tier::Low) < unit_worth(Tier::Mid) && unit_worth(Tier::Mid) < unit_worth(Tier::High));
    }

    /// [r37-econ] (audit item 2) The land-value rebuild writes each
    /// building's cached value from its lot's `lot_value`: a home on a
    /// gravel road keeps the track cap (the rebuild used to drop it).
    #[test]
    fn the_rebuild_keeps_the_track_cap_in_the_cache() {
        use crate::roads::WaySurface;
        let mut w = crate::world::test_util::TestCity::flat().quiet().treasury(5_000_000.0).build();
        w.add_road(&[Vec2::new(-400.0, -300.0), Vec2::new(-400.0, 300.0)], 1, 1);
        w.add_track(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], WaySurface::Gravel);
        w.add_zone(rect(-300.0, 8.0, 200.0, 60.0), LandUse::Residential);
        let on_track: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.usable() && l.land_use == LandUse::Residential && w.lot_on_track(*id)).map(|(id, _)| id).collect();
        assert!(!on_track.is_empty(), "lots along the track");
        let bid = built(&mut w, on_track[0]).expect("a home on the track");
        // A stale cache (as an old rebuild left it): the rebuild puts it right.
        w.buildings[bid].update_rent(0.95);
        w.update_land_value();
        for (id, b) in w.buildings.iter() {
            assert_eq!(b.land_value, w.lot_value(b.lot), "building {id:?}: the cache is the lot's value");
        }
        assert!(w.buildings[bid].land_value <= crate::world::tracks::TRACK_LOT_CAP);
    }

    /// [r37-econ] (audit item 3) A vacant plot is never free: the plots a
    /// buyer assembles cost their land when empty.
    #[test]
    fn vacant_plots_cost_their_land_to_every_buyer() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_zone(rect(-200.0, 8.0, 160.0, 60.0), LandUse::Residential);
        let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential && l.building.is_none()).map(|(id, _)| id).collect();
        assert!(lots.len() >= 2);
        let sum: f64 = lots.iter().map(|l| w.land_price(*l)).sum();
        assert!(sum > 0.0);
        assert_eq!(w.plots_price(&lots), sum);
    }
}
