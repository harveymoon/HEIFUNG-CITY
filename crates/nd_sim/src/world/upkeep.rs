//! [r45-homes] Who keeps a building up, and how well.
//!
//! Every building wears, a cheap one fastest ([`wear_a_day`]).
//!
//! *Homes* are kept up out of their rents. An owner spends a share of every
//! rent on upkeep (`ledger::RENT_UPKEEP`, taken in `collect_rent`), and that
//! money holds the building at what its rents carry ([`World::kept_at`]): a
//! full block on poor land is shabby, one on dear land like new, and one of
//! two landlords does more for the same money than the other. A building
//! under that level is mended a little every day, one over it wears down to
//! it. Nobody pays for a block nobody lives in: it only wears, so a wreck
//! is a building people have left or a fire has gutted. The blocks of a
//! housing estate have one management and one purse.
//!
//! Until this, nothing ever repaired a home. A cheap block was derelict 35
//! to 50 days after it opened, let or not, and each wreck pulled down the
//! land round it without any limit (`land_value::Channel::Wrecks` has one).
//! In the saved cities that made whole quarters of land worth nothing, on
//! which only the cheapest was ever built again: districts that were poor
//! for good, whatever stood round them.
//!
//! *Businesses* that are open, staffed and can pay repair their premises out
//! of their takings before they fall derelict ([`World::keep_up_premises`]).
//!
//! Parks and the city's own structures do not come here: their upkeep is in
//! the city's budget (`daily_update`, `services/fire.rs` `repair_civic`).

use super::*;
use crate::bank::{Account, Kind};
use slotmap::Key;

/// The worst a building wears down to.
const RUIN: f32 = 0.05;
/// How well a home is kept by its class: with next to no rent coming in,
/// and what the rent of a full block adds to that at the class's ordinary
/// rent (a `rent_level` of 1). Cheap rents pay for the roof and the pipes,
/// not for paint; dear ones for everything.
const KEPT: [(f32, f32); 3] = [(0.20, 0.35), (0.35, 0.40), (0.50, 0.40)];
/// What two landlords make of the same money: the worst this much less than
/// the ordinary one, the best this much more.
const LANDLORDS_DIFFER: f32 = 0.2;
/// What a full heritage grant adds to what the rents carry.
const HERITAGE_KEPT: f32 = 0.35;
/// A home under the level its rents carry is mended this much a day.
const MENDED_A_DAY: f32 = 0.03;
/// What a business whose every post is filled mends in passing, a day.
const STAFF_MEND_A_DAY: f32 = 0.006;

/// [r12-hunger] A business's premises run down to this are repaired ...
const PREMISES_REPAIR_AT: f32 = 0.35;
/// ... back to this ...
const PREMISES_REPAIRED: f32 = 0.8;
/// ... for this much a job, out of its money (nothing to pay with, money
/// nor stock: they run down, and a derelict shop takes no customers).
const PREMISES_REPAIR_PER_JOB: f32 = 20.0;

/// What a building wears in a day when nobody does anything about it.
pub(in crate::world) fn wear_a_day(tier: Tier) -> f32 {
    match tier {
        Tier::Low => 0.02,
        Tier::Mid => 0.008,
        Tier::High => 0.002,
    }
}

/// Whether a building is kept up out of rents: homes. (A parking lot on
/// residential land is a business like any other.)
fn lives_on_rents(b: &Building) -> bool {
    b.land_use == LandUse::Residential && (b.homes > 0 || b.business().is_none())
}

impl World {
    /// One building's day of wear, and what its rents or its takings mend.
    /// `full`: every home let, or every post filled.
    pub(super) fn wear_and_repair(&mut self, bid: BuildingId, full: bool) {
        // [stories] A heritage grant keeps the repairs up.
        let wear = wear_a_day(self.buildings[bid].tier) * (1.0 - self.heritage_wear_cut(bid));
        if lives_on_rents(&self.buildings[bid]) {
            let kept = self.kept_at(bid);
            let c = &mut self.buildings[bid].condition;
            *c = match kept {
                Some(k) if *c < k => (*c + MENDED_A_DAY).min(k),
                Some(k) => (*c - wear).max(k),
                None => (*c - wear).max(RUIN),
            };
            return;
        }
        let c = &mut self.buildings[bid].condition;
        *c = (*c - wear + if full { STAFF_MEND_A_DAY } else { 0.0 }).clamp(RUIN, 1.0);
        self.keep_up_premises(bid);
    }

    /// The condition the rents of a building of homes keep it at (`None`:
    /// not homes, or nobody lives there and nobody pays for it).
    /// [r46-estates] The blocks of an estate have one management and one
    /// purse, the rents of all of them, so all are kept at one condition. It
    /// looks after many buildings of one kind and makes as much of the money
    /// as the best landlord: let, they do not run down, however low the rents.
    pub fn kept_at(&self, bid: BuildingId) -> Option<f32> {
        let b = self.buildings.get(bid)?;
        if !lives_on_rents(b) || b.homes == 0 {
            return None;
        }
        let estate = self.housing_of(bid).map(|(_, e, _)| e).filter(|e| !e.design.plan.is_house());
        let (homes, lived) = estate.map_or((b.homes as u32, b.households.len() as u32), |e| self.housing_lived_in(e));
        if lived == 0 {
            return None;
        }
        let paying = lived as f32 / homes as f32;
        let (rent, landlord) = match estate {
            Some(e) => (self.housing_rent_level(e), 1.0 + LANDLORDS_DIFFER),
            None => {
                // A house its household owns pays no rent: they keep it
                // themselves.
                let rent = if b.plot.form.is_some_and(|f| f.owner_occupied()) { 1.0 } else { b.rent_level() };
                // The same landlord does the same everywhere; the town's many
                // small ones (no owner on record) each their own.
                let who = b.plot.owner.map_or(bid.data().as_ffi(), |o| o.data().as_ffi() ^ 0x0E17);
                (rent, 1.0 + LANDLORDS_DIFFER * (2.0 * crate::hash::hash01(self.config.seed, who, 0x4EE9) - 1.0))
            }
        };
        let (least, rents) = KEPT[b.tier.index()];
        Some((least + rents * paying.min(1.0) * rent * landlord + HERITAGE_KEPT * self.heritage_wear_cut(bid)).min(1.0))
    }

    /// Who keeps `bid` in the state it is in, for its card and the remote
    /// API (`None`: the city does, or it is a site).
    pub fn upkeep_note(&self, bid: BuildingId) -> Option<String> {
        let b = self.buildings.get(bid).filter(|b| b.operating() && b.land_use != LandUse::Park && !Self::is_civic_structure(b))?;
        let pct = |c: f32| (c * 100.0).round() as i32;
        if lives_on_rents(b) {
            return Some(match self.kept_at(bid) {
                None => "nobody lives here, so nobody pays for repairs".into(),
                Some(k) if pct(b.condition) < pct(k) => format!("its rents are mending it, up to {}%", pct(k)),
                Some(k) => format!("its rents pay to keep it at {}%", pct(k)),
            });
        }
        b.business()?;
        Some(match Self::repair_bill(b) {
            None => "nobody works here, so nobody pays for repairs".into(),
            Some(_) if b.condition >= PREMISES_REPAIR_AT => format!("its business repairs it when it falls to {}%", pct(PREMISES_REPAIR_AT)),
            Some((cost, true)) => format!("its business pays ${cost:.0} for repairs tonight"),
            Some((cost, false)) => format!("its business does not have the ${cost:.0} for repairs"),
        })
    }

    /// What it costs the business in `b` to repair its premises, and whether
    /// it has that much: its money, or what its shelves are worth at half the
    /// base price (a shop run down past use sold nothing, but kept stocking
    /// up). `None`: closed, or nobody works there.
    fn repair_bill(b: &Building) -> Option<(f32, bool)> {
        let z = b.business().filter(|z| !z.closed && !b.workers.is_empty())?;
        let cost = PREMISES_REPAIR_PER_JOB * b.jobs.max(1) as f32;
        let shelves: f32 = z.kind.recipe().outputs.iter().map(|(r, _)| z.stock_of(*r) * r.base_price() * 0.5).sum();
        Some((cost, z.money.max(0.0) + shelves >= cost))
    }

    /// [r12-hunger] A business that is open and staffed repairs its premises
    /// before they fall derelict, if it can pay; a tenant repairs the
    /// building its unit is in (it stands as its host stands: most of the
    /// derelict grocers were shops under run-down flats). A shop run down
    /// past use took no customers (`takes_customers`) while it went on
    /// stocking its shelves: Harvey's day-80 city had half the grocers of
    /// its oldest quarter standing derelict, open and full, beside
    /// thousands of hungry people.
    /// [r45-homes] Every business: only those with customers did, and works
    /// and offices fell derelict round their staff with money in the bank
    /// (92 of the 148 derelict business buildings of a saved city).
    pub(super) fn keep_up_premises(&mut self, bid: BuildingId) {
        let Some(b) = self.buildings.get(bid) else { return };
        let site = b.unit_of.filter(|h| self.buildings.contains_key(*h)).unwrap_or(bid);
        if self.buildings[site].condition >= PREMISES_REPAIR_AT {
            return;
        }
        let Some((cost, true)) = Self::repair_bill(b) else { return };
        let shop = b.business().is_some_and(|z| z.kind.customers_per_job().is_some());
        if let Some(z) = self.buildings[bid].business_mut() {
            z.spend_today += cost;
        }
        self.transfer(Account::Business(bid), Account::Outside, cost, Kind::Building);
        let host_derelict = site != bid && self.buildings[site].is_derelict();
        self.buildings[site].condition = PREMISES_REPAIRED;
        self.buildings[bid].condition = PREMISES_REPAIRED;
        if host_derelict {
            self.events.push(SimEvent::BuildingChanged(site));
        }
        if shop {
            self.economy.market.food.today.shops_repaired += 1;
        }
    }
}
