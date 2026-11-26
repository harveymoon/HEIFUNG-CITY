//! [r18-power] The Power map: who has power now, who is cut first, the
//! day's worst hour, and what kind of plant the map has room for. Read-only
//! (nothing here changes the world), for the Power map layer, the in-world
//! outage icons, the short-of-power alert and the remote API, so they all
//! say the same thing.
//!
//! The city is one grid: every building is on it, fed by the plants, the
//! batteries and the regional import line ([`crate::power::GRID_IMPORT_MW`]).
//! In a shortfall [`World::power_order`] decides who keeps power: the food
//! chain first, then the dearest tier, the biggest draw first within a tier;
//! the cheap districts go dark first.

use super::*;
use crate::buildings::Tier;

/// A share of power at or above this reads as full.
pub const FULL_SHARE: f32 = 0.98;
/// Under this a building reads as dark (the sim counts under 0.6 as
/// unpowered; the one building at the edge of a shortfall gets the
/// remainder, anything from 0 to 1).
pub const DARK_SHARE: f32 = 0.05;

/// How a building stands on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Supply {
    /// All it asks for.
    Full,
    /// Part of it: the building at the edge of a brownout.
    Cut,
    /// Nothing: a blackout.
    Dark,
}

impl Supply {
    pub fn of(share: f32) -> Supply {
        if share >= FULL_SHARE {
            Supply::Full
        } else if share >= DARK_SHARE {
            Supply::Cut
        } else {
            Supply::Dark
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Supply::Full => "full power",
            Supply::Cut => "power cut back",
            Supply::Dark => "blackout",
        }
    }
}

/// One building that draws power.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerSpot {
    pub id: BuildingId,
    pub lot: LotId,
    /// Its share of what it asks for now, `0..1`.
    pub share: f32,
    /// What it asks for this hour, MW.
    pub need_mw: f32,
    /// Part of the food chain: kept on first ([`World::power_order`]).
    pub food: bool,
    pub tier: Tier,
    /// It went (or would go) dark in the worst hour of the last day.
    pub cut_at_worst: bool,
}

impl PowerSpot {
    pub fn supply(&self) -> Supply {
        Supply::of(self.share)
    }
}

/// The worst hour on the record (the last 24 hours): when the city was
/// furthest short and who went dark then.
#[derive(Clone, Debug, PartialEq)]
pub struct WorstHour {
    pub day: u32,
    pub hour: u8,
    pub demand_mw: f32,
    /// What reached the buildings: the plants, the batteries and the import.
    pub delivered_mw: f32,
    pub short_mw: f32,
    /// Buildings cut at that hour (by the cut-first order on today's city),
    /// how many of them in the food chain, and by tier (`Tier::index`).
    pub cut: u32,
    pub food_cut: u32,
    pub cut_by_tier: [u32; 3],
}

/// What one kind of plant could do on this map.
#[derive(Clone, Debug, PartialEq)]
pub struct PlantFit {
    pub kind: PowerPlantKind,
    /// The map has ground for it.
    pub fits: bool,
    /// Whether it helps in the evening peak (solar does not).
    pub helps_evening: bool,
    /// One line: where it would go and what it gives.
    pub note: String,
}

/// The grid now and on the record.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PowerMap {
    pub hour: u8,
    pub demand_mw: f32,
    /// What the plants (and the incinerators) put out now.
    pub plants_mw: f32,
    pub battery_out_mw: f32,
    pub imported_mw: f32,
    /// The regional line's limit.
    pub import_line_mw: f32,
    /// What reached the buildings now, and how far it fell short.
    pub delivered_mw: f32,
    pub short_mw: f32,
    pub served: f32,
    /// Every building that draws power, in the cut-first order reversed
    /// (the first to lose power first).
    pub spots: Vec<PowerSpot>,
    pub full: u32,
    pub cut: u32,
    pub dark: u32,
    /// Food-chain buildings without full power now.
    pub food_off: u32,
    /// Hours of the last 24 on the record short of power (served under 98%).
    pub short_hours: u32,
    pub worst: Option<WorstHour>,
    /// The day ahead's highest demand: (hour, MW).
    pub peak_ahead: Option<(u8, f32)>,
}

impl World {
    /// [r18-power] Who is powered first in a shortfall (the sim's own order,
    /// [`World::power_order`]) at `hour` and `temp_c`, with each building's
    /// draw. The first in the list are the last to lose power.
    pub fn power_cut_order(&self, hour: f32, temp_c: f32) -> Vec<(BuildingId, f32)> {
        self.power_order(hour, temp_c)
    }

    /// [r18-power] The Power map now (see the module docs).
    pub fn power_map(&self) -> PowerMap {
        let p = &self.economy.power;
        let (hour, temp) = (self.grid_hour(), self.weather.temp_c);
        let delivered = p.served.clamp(0.0, 1.0) * p.demand_mw;
        let mut m = PowerMap {
            hour: self.clock.hour() as u8,
            demand_mw: p.demand_mw,
            plants_mw: (p.supply_mw - p.curtailed_mw).max(0.0),
            battery_out_mw: p.battery_out_mw,
            imported_mw: p.imported_mw,
            import_line_mw: crate::power::GRID_IMPORT_MW,
            delivered_mw: delivered,
            short_mw: (p.demand_mw - delivered).max(0.0),
            served: p.served,
            ..Default::default()
        };
        // The worst hour of the last day, and who it cut.
        let worst = self.economy.history.hours.iter().rev().take(24).filter(|r| r.demand_mw > 0.0 && r.served < FULL_SHARE).max_by(|a, b| (a.demand_mw * (1.0 - a.served)).total_cmp(&(b.demand_mw * (1.0 - b.served))));
        m.short_hours = self.economy.history.hours.iter().rev().take(24).filter(|r| r.demand_mw > 0.0 && r.served < FULL_SHARE).count() as u32;
        let mut cut_then: std::collections::HashSet<BuildingId> = Default::default();
        if let Some(r) = worst {
            let order = self.power_order(r.hour as f32, r.temp_c);
            let total: f32 = order.iter().map(|(_, d)| *d).sum();
            let mut remaining = r.served.clamp(0.0, 1.0) * total + 1e-3;
            let mut w = WorstHour { day: r.day, hour: r.hour, demand_mw: r.demand_mw, delivered_mw: r.demand_mw * r.served.clamp(0.0, 1.0), short_mw: r.demand_mw * (1.0 - r.served.clamp(0.0, 1.0)), cut: 0, food_cut: 0, cut_by_tier: [0; 3] };
            for (id, need) in order {
                if need <= 0.0 {
                    continue;
                }
                let share = if remaining >= need { 1.0 } else { remaining / need };
                remaining = (remaining - need).max(0.0);
                if share < FULL_SHARE {
                    cut_then.insert(id);
                    let b = &self.buildings[id];
                    w.cut += 1;
                    w.cut_by_tier[b.tier.index()] += 1;
                    if is_food(b) {
                        w.food_cut += 1;
                    }
                }
            }
            m.worst = Some(w);
        }
        // Everyone drawing power now, the first to be cut first.
        let order = self.power_order(hour, temp);
        for (id, need) in order.into_iter().rev() {
            let b = &self.buildings[id];
            if need <= 0.0 && crate::power::demand_mw(b) <= 0.0 {
                continue;
            }
            let spot = PowerSpot { id, lot: b.lot, share: b.powered.clamp(0.0, 1.0), need_mw: need, food: is_food(b), tier: b.tier, cut_at_worst: cut_then.contains(&id) };
            match spot.supply() {
                Supply::Full => m.full += 1,
                Supply::Cut => m.cut += 1,
                Supply::Dark => m.dark += 1,
            }
            if spot.food && spot.supply() != Supply::Full {
                m.food_off += 1;
            }
            m.spots.push(spot);
        }
        m.peak_ahead = self.grid_day_ahead().into_iter().max_by(|a, b| a.demand_mw.total_cmp(&b.demand_mw)).map(|h| (h.hour, h.demand_mw));
        m
    }

    /// [r18-power] What each kind of plant could do on this map: whether
    /// the ground for it is here (a fast river, the sea shore, a free hot
    /// spot) and a line on what it gives. For the short-of-power alert's
    /// "what to build".
    pub fn power_fits(&self) -> Vec<PlantFit> {
        let l = &self.landscape;
        let fast: Vec<&crate::landscape::River> = l.rivers.iter().filter(|r| r.current >= crate::landscape::MIN_HYDRO_CURRENT).collect();
        let used_spots = self.buildings.values().filter(|b| b.plant == Some(PowerPlantKind::Geothermal)).filter_map(|b| self.lots.get(b.lot)).filter_map(|lot| l.hot_spot_at(lot.center).map(|h| h.pos)).collect::<Vec<_>>();
        let free_spots = l.hot_spots.iter().filter(|h| !used_spots.iter().any(|u| u.distance(h.pos) < 1.0)).count();
        PowerPlantKind::ALL
            .into_iter()
            .map(|k| {
                let mw = k.capacity_mw();
                let (fits, note) = match k {
                    PowerPlantKind::Coal => (true, format!("about {mw:.0} MW day and night on a big industrial lot; dirty air and noise round it")),
                    PowerPlantKind::Nuclear => (true, format!("about {mw:.0} MW day and night on a big lot, the dearest to build; it waits for its fuel convoy")),
                    PowerPlantKind::Wind => (true, format!("up to {mw:.0} MW a lot when the wind blows; windier ground gives more")),
                    PowerPlantKind::Solar => (true, format!("up to {mw:.0} MW a lot, by day only: no help in the evening peak")),
                    PowerPlantKind::Hydro => {
                        if fast.is_empty() {
                            (false, "no river here runs fast enough".to_string())
                        } else {
                            (true, format!("about {mw:.0} MW day and night beside {} fast river{}", fast.len(), if fast.len() == 1 { "" } else { "s" }))
                        }
                    }
                    PowerPlantKind::Tidal => {
                        if l.sea.is_some() {
                            (true, format!("about {mw:.0} MW on the sea shore"))
                        } else {
                            (false, "this map has no sea".to_string())
                        }
                    }
                    PowerPlantKind::Geothermal => {
                        if free_spots == 0 {
                            (false, if l.hot_spots.is_empty() { "no hot ground on this map".to_string() } else { "every hot spot already has a plant".to_string() })
                        } else {
                            (true, format!("about {mw:.0} MW day and night over {free_spots} free hot spot{} (the steaming vents)", if free_spots == 1 { "" } else { "s" }))
                        }
                    }
                };
                PlantFit { kind: k, fits, helps_evening: k != PowerPlantKind::Solar, note }
            })
            .collect()
    }
}

/// In the food chain: kept on first (`World::power_order`).
fn is_food(b: &Building) -> bool {
    b.business.as_ref().is_some_and(|z| !z.closed && super::food_need::feeds_people(z.kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zoning::LandUse;

    fn square(x0: f32, y0: f32, s: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x0 + s, y0), Vec2::new(x0 + s, y0 + s), Vec2::new(x0, y0 + s)]
    }

    /// A town with no plants, short of power: the map counts who is dark,
    /// lists the first to be cut first, and finds the worst hour on the
    /// record; reading it changes nothing.
    #[test]
    fn power_map_reads_the_grid_and_changes_nothing() {
        let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(-390.0, 10.0, 380.0), LandUse::Residential);
        w.add_zone(square(10.0, 10.0, 380.0), LandUse::Industrial);
        let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, _)| id).collect();
        for l in lots {
            w.build_on(l);
        }
        let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
        for id in ids {
            w.finish_construction(id);
            // Big, so the import line cannot carry the town.
            w.buildings[id].floors = 40;
        }
        w.allocate_power();
        w.record_hour();
        let before = w.to_ron().unwrap();
        let m = w.power_map();
        assert_eq!(w.to_ron().unwrap(), before, "reading the map changes nothing");
        assert!(m.demand_mw > m.import_line_mw, "{m:?}");
        assert!(m.short_mw > 0.0 && m.served < 1.0);
        assert!(m.dark > 0 && m.full > 0, "some dark, some lit: {} {}", m.dark, m.full);
        assert_eq!((m.full + m.cut + m.dark) as usize, m.spots.len());
        // The first in the list are the first cut: dark ones come before lit ones.
        let first_lit = m.spots.iter().position(|s| s.supply() == Supply::Full).unwrap();
        assert!(m.spots[..first_lit].iter().all(|s| s.supply() != Supply::Full));
        let worst = m.worst.as_ref().expect("a short hour on the record");
        assert!((worst.short_mw - m.short_mw).abs() < 1.0, "{worst:?} vs {}", m.short_mw);
        assert_eq!(worst.cut, m.cut + m.dark, "the same buildings go dark in the replay");
        assert!(m.spots.iter().filter(|s| s.supply() != Supply::Full).all(|s| s.cut_at_worst));
        assert_eq!(m.short_hours, 1);
        let fits = w.power_fits();
        assert_eq!(fits.len(), PowerPlantKind::ALL.len());
        assert!(fits.iter().any(|f| f.kind == PowerPlantKind::Coal && f.fits));
        assert!(fits.iter().any(|f| f.kind == PowerPlantKind::Solar && !f.helps_evening));
    }
}
