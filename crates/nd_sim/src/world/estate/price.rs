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
        let land = land_worth(self.plot_area(bid), b.land_value);
        let (homes, jobs) = b.planned_capacity();
        // [r42-density] The building's size, not how full its floors are.
        let jobs = if b.operating() { jobs.min(b.posts_as_opened().saturating_add(b.back_jobs)) } else { jobs };
        let structure = (homes as f64 + jobs as f64) * unit_worth(b.tier) * (0.4 + 0.6 * b.condition as f64);
        let goodwill = b.business().map_or(0.0, |z| {
            let n = z.books.len().max(1) as f64;
            let profit: f64 = z.books.iter().map(|d| (d.revenue - d.spend) as f64).sum::<f64>() / n;
            (profit * 365.0).max(0.0)
        });
        let grand = match b.plot.form {
            Some(Form::Mansion) => 3.0,
            Some(Form::McMansion) => 1.6,
            _ => 1.0,
        };
        ((land + structure + goodwill) * grand).round()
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
