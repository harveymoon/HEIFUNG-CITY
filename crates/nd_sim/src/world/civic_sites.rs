//! [r19-civic] The city's own buildings take time to build (Harvey
//! 2026-11-27: "buildings we want also need to take time to build,
//! currently they just pop in").
//!
//! A structure put down with the Build window (a service or attraction, a
//! power plant or battery, a bus depot, a rail station or yard, a metro
//! station, a city car park, a cargo hub) starts as a building site, as a
//! zoned building does: fenced, scaffolded, a crane, its job put out to
//! tender among the city's contractors (`world/builders.rs`), else to a
//! firm from out of town that drives its crew in and works at
//! [`Construction::OUT_OF_TOWN_PACE`], its materials delivered in four
//! quarters. Its build time is by its price ([`Construction::civic_days`]):
//! a clinic two or three days, a stadium or a nuclear plant weeks.
//!
//! It does nothing until it opens: every system that lets a building act
//! on the city asks [`Building::operating`] (no coverage, no megawatts, no
//! staff beyond the crew, no trains, buses or metro calling), and on
//! opening it takes on the staff and car park it was placed with
//! ([`crate::buildings::CivicPlan`]).
//!
//! *Money.* The treasury pays the structure's price once, up front, when it
//! is placed, as before. The builder's price and materials are paid out of
//! that (booked from outside the city, `World::site_payer`): the treasury is
//! never charged a second time, and a contractor in town earns the work.
//! "Rush" (`World::rush_civic_site`) opens a site at once for a quarter of
//! the price still to build, paid from the treasury.
//!
//! Old saves: everything already standing has no site and stays built.
//! Docks go up as sites since r19-flags (flag 28); airports and cable-car
//! stations since r19-feat1 (no flights, no cabins until they open).

use super::*;
use crate::buildings::CivicPlan;
use crate::services::Placeable;

/// [r19-civic] Share of a structure's price still to build that a rush costs.
pub const RUSH_SHARE: f32 = 0.25;

impl World {
    /// [r19-civic] `id`, just put down with the Build window and paid for,
    /// becomes a building site with the staff and parking it was given
    /// kept for its opening. What stood on the lot is cleared first (the
    /// site waits for the wrecking crew, as a redevelopment does).
    pub(super) fn start_civic_site(&mut self, id: BuildingId) {
        if !self.config.civic_sites {
            return;
        }
        let Some(what) = self.placed_as(id) else { return };
        // [r19-flags] Docks go up as sites too (flag 28); [r19-feat1]
        // airports too.
        if matches!(what, Placeable::Toll(_)) {
            return;
        }
        let Some(b) = self.buildings.get(id) else { return };
        let price = Self::civic_price(what, b);
        self.start_civic_site_priced(id, price);
    }

    /// [r19-feat1] [`World::start_civic_site`] for a structure the Build
    /// window does not list (a cable-car station's own building), at
    /// `price`.
    pub(super) fn start_civic_site_priced(&mut self, id: BuildingId, price: f32) {
        if !self.config.civic_sites {
            return;
        }
        let Some(b) = self.buildings.get(id) else { return };
        if b.construction.is_some() {
            return;
        }
        let days = Construction::civic_days(price);
        let b = &mut self.buildings[id];
        let plan = CivicPlan { jobs: b.jobs, parking: b.parking_capacity };
        b.construction = Some(Construction::civic(days, plan));
        b.recompute_capacity();
        self.events.push(SimEvent::BuildingChanged(id));
    }

    /// What `what` cost to place (a plant by its site's scale).
    fn civic_price(what: Placeable, b: &Building) -> f32 {
        match what {
            Placeable::Plant(k) => k.cost_at(b.plant_scale.unwrap_or(1.0)),
            _ => what.cost(),
        }
    }

    /// [r19-civic] Is `id` one of the city's own structures still going up?
    pub fn is_civic_site(&self, id: BuildingId) -> bool {
        self.buildings.get(id).is_some_and(|b| b.is_civic_site())
    }

    /// [r19-civic] The city's own structures still going up.
    pub fn civic_sites(&self) -> Vec<BuildingId> {
        self.buildings.iter().filter(|(_, b)| b.is_civic_site()).map(|(id, _)| id).collect()
    }

    /// [r19-civic] The day a site should open at its crew's pace, counting
    /// stalls as if every truck came now.
    pub fn site_opens_day(&self, id: BuildingId) -> Option<u64> {
        let c = self.buildings.get(id)?.construction.as_ref()?;
        let left = (1.0 - c.progress).max(0.0) * c.days / self.site_factor(id, self.has_local_trade()).max(0.01);
        Some(self.clock.day() + left.ceil() as u64)
    }

    /// [r19-civic] Power plants being built: their nameplate megawatts, and
    /// the earliest day one opens. `(0, None)` when none is.
    pub fn power_under_construction(&self) -> (f32, Option<u64>) {
        let mut mw = 0.0;
        let mut first: Option<u64> = None;
        for (id, b) in self.buildings.iter() {
            if b.plant.is_none() || !self.is_civic_site(id) {
                continue;
            }
            mw += self.plant_capacity_mw(b);
            if let Some(d) = self.site_opens_day(id) {
                first = Some(first.map_or(d, |f| f.min(d)));
            }
        }
        (mw, first)
    }

    /// [r19-civic] What a rush of `id` costs now: a quarter of its price
    /// for the share still to build. `None` when it is no city site.
    pub fn rush_price(&self, id: BuildingId) -> Option<f32> {
        let b = self.buildings.get(id)?;
        let c = b.construction.as_ref().filter(|c| c.civic.is_some())?;
        let what = self.placed_as(id)?;
        Some(Self::civic_price(what, b) * RUSH_SHARE * (1.0 - c.progress).clamp(0.0, 1.0))
    }

    /// [r19-civic] Open a city site at once, paying its rush price from the
    /// treasury (crews on double shifts, materials by courier). Whatever
    /// stood there is cleared with it.
    pub fn rush_civic_site(&mut self, id: BuildingId) -> Result<f32, String> {
        let Some(price) = self.rush_price(id) else { return Err("not one of the city's buildings under construction".into()) };
        if self.economy.treasury < price {
            return Err(format!("the treasury has {:.0}; rushing it costs {:.0}", self.economy.treasury, price));
        }
        let name = self.buildings[id].name.clone();
        self.economy.debit_item(Flow::Construction, price, Item::Named(format!("rush: {name}")));
        self.finish_construction(id);
        Ok(price)
    }

    /// [r19-civic] Open every city site now (tests and scripts skip the
    /// wait, as with `finish_construction`).
    pub fn open_civic_sites(&mut self) {
        for id in self.civic_sites() {
            self.finish_construction(id);
        }
    }

    /// [r19-civic] A city structure just opened: its staff and car park as
    /// placed, then what its kind needs to start work.
    pub(super) fn civic_site_opened(&mut self, bid: BuildingId, plan: CivicPlan, car_access: bool) {
        let Some(b) = self.buildings.get_mut(bid) else { return };
        b.jobs = plan.jobs;
        b.parking_capacity = if car_access { plan.parking } else { 0 };
        let (service, metro) = (b.service.is_some(), b.metro);
        if service {
            self.refresh_coverage();
        }
        if metro {
            self.subway.version += 1;
        }
    }
}
