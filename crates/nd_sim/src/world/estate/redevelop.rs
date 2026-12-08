//! [r25-tall] (Harvey flag 10) Redevelopment pressure: the land market
//! rebuilding what stands on land worth far more than it, by itself and at
//! the pace real cities do it.
//!
//! A building is *under pressure* when the land under it supports a dearer
//! tier than it has (a cheap block on dear land), when it is a low-rise in
//! the shadow of a tower, or when the ground has been zoned for another
//! use under it, and a new building there would be worth at least
//! [`REDEV_MIN_GAIN`] times what the old one sells for (a going business's
//! goodwill is in the price, so a thriving shop is dear to buy out and a
//! cheap one is not). Each game day such a building has a small chance
//! that a developer's offer is accepted; its households then get the usual
//! notice, and when that is up it is sold, pulled down and rebuilt to what
//! the land supports (`World::buy_out_and_rebuild`).
//!
//! The pace is calibrated to real turnover (sources in
//! `docs/redevelopment_pressure.md`): 1.5% of such buildings a year just
//! over the line, 6% a year where the new building is worth six times the
//! old, twice that for a bottom-tier building on high-tier land (the first
//! to go), never more than 15% a year. A game year is four game days
//! (`life::DAYS_PER_YEAR`, the scale of births and deaths), so the daily
//! chance is a quarter of the yearly rate: a street of walk-ups left
//! behind by its land takes years to turn over, a building at a time.
//! Before this a cheap building was rebuilt on its third day on high-tier
//! land, whole streets on the same night.
//!
//! Never under pressure: the city's own buildings, parks, anything in a
//! historic district, league towers, corporate and elite holdings, homes
//! bought outright (`World::may`), and nothing under 3 game years old.

use super::*;
use slotmap::Key;

/// Game days a building stands before the market looks at it again
/// (3 game years): nobody pulls down a new building.
pub const REDEV_MIN_AGE_DAYS: u64 = 12;
/// A new building on the land must be worth this many times what the old
/// one sells for before a developer bothers.
pub const REDEV_MIN_GAIN: f32 = 2.0;
/// On ground zoned for another use the old use cannot be rebuilt or
/// extended: any deal that pays (the buy-out's own 1.2) will do.
pub const REDEV_MIN_GAIN_REZONED: f32 = 1.2;
/// The gain at which the yearly rate is [`REDEV_RATE_FULL`].
pub const REDEV_FULL_GAIN: f32 = 6.0;
/// Share of buildings under pressure sold and rebuilt in a real year, just
/// over the line and at the full gain.
pub const REDEV_RATE_AT_LINE: f32 = 0.015;
pub const REDEV_RATE_FULL: f32 = 0.06;
/// A bottom-tier building on high-tier land (the Stacks beside the
/// towers) is first in line: this many times the rate.
pub const REDEV_FIRST_IN_LINE: f32 = 2.0;
/// A low-rise within [`TOWER_SHADOW_M`] of a tower.
pub const REDEV_TOWER_SHADOW: f32 = 1.5;
/// A building on ground zoned for another use (non-conforming).
pub const REDEV_NON_CONFORMING: f32 = 1.5;
/// The yearly rate is never over this.
pub const REDEV_RATE_MAX: f32 = 0.15;
/// [r25-dense] On a dense, full, cheap block the rate is divided by
/// `1 + households / this`: a full block of 20 families goes at half the
/// rate (a block full of families is the slowest and dearest to clear).
pub const REDEV_HOUSEHOLDS_HALF: f32 = 20.0;
/// A tower presses on the low-rises this near its plot's middle (m).
pub const TOWER_SHADOW_M: f32 = 60.0;
/// Floors from which a building casts that shadow (league towers always).
pub const TOWER_SHADOW_FLOORS: u8 = 30;
/// A low-rise: up to this many floors.
pub const LOW_RISE_FLOORS: u8 = 6;

/// Why and how hard the land market presses on a building
/// (`World::redev_case`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RedevCase {
    /// What a new building on the land would be worth over what this one
    /// sells for.
    pub gain: f32,
    /// The tier the land supports (the district's look counted).
    pub tier: Tier,
    /// The floors a rebuild would have, about.
    pub floors: u8,
    /// A bottom-tier building on high-tier land.
    pub first_in_line: bool,
    /// A low-rise beside a tower.
    pub tower_shadow: bool,
    /// On ground since zoned for another use.
    pub non_conforming: bool,
    /// Chance in a real year that it is sold and rebuilt.
    pub rate_per_year: f32,
}

impl RedevCase {
    /// The chance on one game day.
    pub fn rate_per_day(&self) -> f32 {
        crate::life::per_day(self.rate_per_year)
    }
}

/// The yearly rate for a `gain`, before the multipliers.
pub fn redev_base_rate(gain: f32) -> f32 {
    let t = ((gain - REDEV_MIN_GAIN) / (REDEV_FULL_GAIN - REDEV_MIN_GAIN)).clamp(0.0, 1.0);
    REDEV_RATE_AT_LINE + (REDEV_RATE_FULL - REDEV_RATE_AT_LINE) * t
}

impl World {
    /// Where the towers stand (league towers going up or built, and any
    /// building of [`TOWER_SHADOW_FLOORS`] or more), for the shadow test.
    pub fn tower_spots(&self) -> Vec<(BuildingId, Vec2)> {
        self.buildings
            .iter()
            .filter(|(_, b)| b.demolition.as_ref().is_none_or(|d| !d.clear_lot) && (b.plot.tower.is_some() || (b.floors >= TOWER_SHADOW_FLOORS && b.land_use != LandUse::Park)))
            .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, l.center)))
            .collect()
    }

    /// [r25-dense] The most floors a market rebuild of `bid` may have on
    /// the ground it stands on (`towers::floors_for_plot`).
    pub fn rebuild_floor_cap(&self, bid: BuildingId) -> u8 {
        let Some(b) = self.buildings.get(bid) else { return crate::towers::PENCIL_FLOORS };
        let lots = b.plot.lots(b.lot);
        let area: f32 = lots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
        crate::towers::floors_for_plot(area, b.land_use, lots.len() > 1)
    }

    /// [r25-dense] The tier a land market sale of `bid` rebuilds at: the
    /// land's, the district's look counted, never under what stands.
    pub fn sale_tier(&self, bid: BuildingId) -> Tier {
        let Some(b) = self.buildings.get(bid) else { return Tier::Low };
        if b.land_use == LandUse::Residential && b.tier == Tier::Low && self.keeps_cheap(b.lot) {
            return Tier::Low;
        }
        let land = Tier::for_land_value(self.lot_value(b.lot));
        b.look.map_or(land, |l| self.look_tier_at(l, land, b.lot)).max(b.tier)
    }

    /// The land market's case for rebuilding `bid`, or `None` when nothing
    /// presses on it (or it is not the market's to buy).
    pub fn redev_case(&self, bid: BuildingId) -> Option<RedevCase> {
        self.redev_case_with(bid, &self.tower_spots())
    }

    pub(in crate::world) fn redev_case_with(&self, bid: BuildingId, towers: &[(BuildingId, Vec2)]) -> Option<RedevCase> {
        let b = self.buildings.get(bid)?;
        // The cheap tests first (this runs over every building at midnight).
        let tick = self.clock.tick;
        if tick.saturating_sub(b.built_tick) < REDEV_MIN_AGE_DAYS * 1440 || b.plot.form.is_some() || b.plot.megablock.is_some() || b.plot.merged() {
            return None;
        }
        let non_conforming = self.estate.rezoned.contains_key(&b.lot);
        if !non_conforming && !matches!(b.land_use, LandUse::Residential | LandUse::Commercial | LandUse::Entertainment) {
            return None;
        }
        // Promised to a tower's site: that deal is done. [r25-dense] A
        // holdout sells to its tower in its own time (`settle_holdouts`).
        if self.estate.reserved.contains_key(&b.lot) || b.is_tenant() || self.may(bid, MarketAction::Buy).is_err() || self.estate.holdouts.contains_key(&bid) {
            return None;
        }
        // [r18-jobs] A firm that has just grown in place is left alone.
        if b.extension.is_some_and(|x| x.active || tick < x.done_tick + super::super::job_growth::EXTENSION_COOLDOWN_DAYS * 1440) {
            return None;
        }
        let lot = self.lots.get(b.lot)?;
        let value = self.lot_value(b.lot);
        let land_tier = Tier::for_land_value(value);
        // [districts] What the district's look builds on such land.
        // [r25-dense] (the Walled Quarter's on a dense block: Low)
        let tier = b.look.map_or(land_tier, |l| self.look_tier_at(l, land_tier, b.lot));
        // [r25-dense] (Harvey's answer 3) A cheap block of homes on a
        // dense, full, cheap block stays cheap: no pressure to a dearer
        // tier, and what does press on it (a tower's shadow, a rezoning)
        // presses the slower the more households would have to move.
        // [r25-dense] ... and in the Walled Quarter and the Shantytown a
        // cheap block is never sold for a dearer tier (it stacks up).
        let keeps_cheap = b.land_use == LandUse::Residential && b.tier == Tier::Low && (self.keeps_cheap(b.lot) || (self.stacks_quarter(b.lot, b.look) && self.lot_block(b.lot).is_some()));
        let tier = if keeps_cheap { Tier::Low } else { tier };
        let first_in_line = b.tier == Tier::Low && land_tier == Tier::High && !keeps_cheap;
        let tower_shadow = b.floors <= LOW_RISE_FLOORS && towers.iter().any(|(t, p)| *t != bid && p.distance(lot.center) <= TOWER_SHADOW_M);
        // (A building far lower than the street's foot traffic asks for is
        // the densifying developers', `World::densify`, a few a day.)
        let old = b.floors;
        if !(tier > b.tier || first_in_line || tower_shadow || non_conforming) {
            return None;
        }
        // [r25-dense fix pass] A shop, workshop or venue the land has
        // outgrown is rebuilt by its third day on high-tier land, as on
        // main (`daily_update`); the market presses on businesses only in
        // a tower's shadow and on ground zoned for another use.
        if b.land_use != LandUse::Residential && !tower_shadow && !non_conforming {
            return None;
        }
        let tier = tier.max(b.tier);
        // As a buy-out builds: towards what the land density allows, up to
        // three times as tall and two floors.
        // [r25-dense] ... and what the plot carries.
        let cap = self.height_cap(b.lot).min(self.rebuild_floor_cap(bid));
        let step = old.saturating_mul(3).saturating_add(2);
        let floors = self.pressure_floors(b.lot).min(cap).min(step).max(old.saturating_add(1)).min(cap.max(old.saturating_add(1)));
        // [r25-dense] A block of homes rebuilt dearer only without a net
        // loss of homes (else no case).
        let (tier, floors) = self.rebuild_keeping_homes(bid, tier, floors, cap.max(old.saturating_add(1)))?;
        let gain = (self.value_of_new(bid, tier, floors) / self.sale_price(bid).max(1.0)) as f32;
        if gain < if non_conforming { REDEV_MIN_GAIN_REZONED } else { REDEV_MIN_GAIN } {
            return None;
        }
        let mut rate = redev_base_rate(gain);
        if first_in_line {
            rate *= REDEV_FIRST_IN_LINE;
        }
        if tower_shadow {
            rate *= REDEV_TOWER_SHADOW;
        }
        if non_conforming {
            rate *= REDEV_NON_CONFORMING;
        }
        if keeps_cheap {
            rate /= 1.0 + b.households.len() as f32 / REDEV_HOUSEHOLDS_HALF;
        }
        Some(RedevCase { gain, tier, floors, first_in_line, tower_shadow, non_conforming, rate_per_year: rate.min(REDEV_RATE_MAX) })
    }

    /// [r25-tall] Every building's case, the towers looked up once (for
    /// reports and probes).
    pub fn redev_cases(&self) -> Vec<(BuildingId, RedevCase)> {
        let towers = self.tower_spots();
        self.buildings.keys().filter_map(|b| self.redev_case_with(b, &towers).map(|c| (b, c))).collect()
    }

    /// "redevelopment pressure: the land supports high tier, 9 floors (4.1x
    /// its price); about 12% a year" for the building card, or "under
    /// offer: ..." once a developer's offer is in (None: no pressure).
    pub fn redev_note(&self, bid: BuildingId) -> Option<String> {
        let b = self.buildings.get(bid)?;
        if !b.operating() {
            return None;
        }
        if let Some(day) = b.redev_offer {
            return Some(match b.notice_until {
                Some(end) => format!("sold to a developer (offer day {}): comes down when the tenants' notice is up, day {}", day + 1, end + 1),
                None => format!("sold to a developer (offer day {}): comes down for a new building", day + 1),
            });
        }
        let c = self.redev_case(bid)?;
        let mut why: Vec<&str> = Vec::new();
        if c.first_in_line {
            why.push("bottom tier on high-value land");
        }
        if c.tower_shadow {
            why.push("low-rise beside a tower");
        }
        if c.non_conforming {
            why.push("non-conforming use");
        }
        let why = if why.is_empty() { String::new() } else { format!(" ({})", why.join(", ")) };
        Some(format!(
            "redevelopment pressure{why}: the land supports {} tier, {} floors, worth {:.1}x this building's price; about {:.0}% a year that a developer buys it",
            c.tier.label().to_lowercase(),
            c.floors,
            c.gain,
            c.rate_per_year * 100.0
        ))
    }

    /// Midnight: deals already agreed are closed where the notice is up,
    /// then today's offers are made. A building's draw is a hash of the
    /// city's seed, the building and the day (no world random numbers).
    pub(in crate::world) fn redevelopment_pressure(&mut self) {
        // A save from before the rule: the notices standing in it were
        // given under the three-day rule, a street at a time. They are
        // withdrawn (nothing comes down because the save was loaded); the
        // buildings are under the market's pressure like any other.
        if !self.estate.redev_market {
            self.estate.redev_market = true;
            let old: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.notice_until.is_some() && b.redev_offer.is_none() && !self.estate.reserved.contains_key(&b.lot)).map(|(id, _)| id).filter(|id| !self.in_densify_deal(*id)).collect();
            for bid in old {
                self.withdraw_notice(bid);
            }
        }
        self.close_offers();
        let today = self.clock.day();
        let towers = self.tower_spots();
        // [r19-housing] In a housing crisis no block of homes is sold from
        // under its tenants; [r21-homeless] and only while they fit in the
        // free homes left.
        let crisis = self.cheap_homes_crisis();
        let mut room = self.rehousing_room();
        let seed = self.stream_seed(Stream::Estate) ^ 0x7A11_5A1E;
        // No case's daily chance is over this: a building whose draw is
        // above it is passed over before its case is worked out (most of
        // them, every night).
        let most = crate::life::per_day(REDEV_RATE_MAX);
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for bid in ids {
            let draw = crate::hash::hash01(seed, bid.data().as_ffi(), today);
            if draw >= most {
                continue;
            }
            let b = &self.buildings[bid];
            // Under another deal (a densifying developer's, a tower's site).
            if b.redev_offer.is_some() || b.notice_until.is_some() || !b.operating() || self.in_densify_deal(bid) {
                continue;
            }
            let Some(case) = self.redev_case_with(bid, &towers) else { continue };
            if draw >= case.rate_per_day() {
                continue;
            }
            let b = &self.buildings[bid];
            if b.land_use == LandUse::Residential {
                let tenants = b.households.len() as i64;
                let own = b.free_homes() as i64;
                if crisis || (tenants > 0 && tenants > room - own) {
                    self.estate.stats.redev_held_total += 1;
                    continue;
                }
                room -= tenants + own;
            }
            self.estate.stats.redev_offers_total += 1;
            self.make_offer(bid);
        }
    }

    /// A developer's offer for `bid` is accepted today: an empty building
    /// or a shop is sold and comes down at once, a block of homes when its
    /// households' notice is up. True if it was sold today.
    pub fn make_offer(&mut self, bid: BuildingId) -> bool {
        let today = self.clock.day();
        let Some(b) = self.buildings.get_mut(bid) else { return false };
        if b.redev_offer.is_none() {
            b.redev_offer = Some(today);
        }
        self.close_offer(bid)
    }

    /// The land market's deals agreed on earlier days, and the plots bought
    /// for a tower's or a headquarters' site (`take_plots_for`), are closed
    /// once the tenants have left or their notice is up. Only those: a
    /// densifying developer closes its own deals (`close_densify_deals`),
    /// and a notice with no deal behind it lapses (`daily_update`).
    fn close_offers(&mut self) {
        let today = self.clock.day();
        let open: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.redev_offer.is_some()).map(|(id, _)| id).collect();
        for bid in open {
            let Some(b) = self.buildings.get_mut(bid) else { continue };
            if !b.operating() {
                b.redev_offer = None;
                continue;
            }
            let ready = b.households.is_empty() || b.notice_until.is_none_or(|end| today >= end);
            if !ready {
                continue;
            }
            // Bought for a tower's or a headquarters' site (`take_plots_for`):
            // the notice is up, it comes down and its plot joins the site.
            let lot = b.lot;
            if let Some(site) = self.estate.reserved.get(&lot).copied().filter(|s| *s != bid && self.buildings.contains_key(*s)) {
                let memory = format!("Our block was bought for {}. We had to go.", self.buildings[site].name);
                self.buildings[bid].redev_offer = None;
                self.demolish_with(bid, None, Some(&memory));
                self.tag_demolition(bid, crate::buildings::DemolitionReason::Landmark);
                self.claim_reserved(lot);
                continue;
            }
            self.close_offer(bid);
        }
    }

    /// Try to close the deal on `bid`: the buy-out, the wreckers, the new
    /// building. If the sums no longer work and no notice is running, the
    /// developer walks away.
    fn close_offer(&mut self, bid: BuildingId) -> bool {
        let today = self.clock.day();
        // An offer that has gone round the notice twice with no deal is off.
        let stale = self.buildings.get(bid).and_then(|b| b.redev_offer).is_some_and(|d| today > d + 2 * crate::citizens::EVICTION_NOTICE_DAYS + 2);
        if stale {
            self.withdraw_notice(bid);
            self.buildings[bid].redev_offer = None;
            self.estate.stats.redev_lapsed_total += 1;
            return false;
        }
        let mut rng = self.erng(erng_salt::REDEVELOP ^ bid.data().as_ffi().wrapping_mul(0x9E37_79B9));
        let (name, pos) = {
            let b = &self.buildings[bid];
            (b.name.clone(), self.lots.get(b.lot).map(|l| l.center).unwrap_or_default())
        };
        let case = self.redev_case(bid);
        // One building, one sale (no lot assembly here: a sale that took
        // the four plots next door would be five times the yearly rate;
        // the densifying developers assemble, `World::densify`). Rebuilt
        // at the tier the land supports, whatever the town is short of.
        // [r25-dense] With no case left on closing day (the gain fell
        // under the line while the notice ran), still the land's tier, not
        // the demand of the tenants' own searches.
        let tier = case.map(|c| c.tier).unwrap_or_else(|| self.sale_tier(bid));
        let step = self.buy_out_step(bid, &mut rng, Some(tier));
        if step == super::growth::DealStep::Done {
            if let Some(b) = self.buildings.get_mut(bid) {
                b.redev_offer = None;
            }
            self.estate.stats.redev_sales_total += 1;
            if let Some(c) = case {
                let tick = self.clock.tick;
                let why = if c.non_conforming {
                    "the ground is zoned for another use"
                } else if c.first_in_line {
                    "a cheap building on dear land"
                } else if c.tower_shadow {
                    "a low-rise beside a tower"
                } else {
                    "the land is worth more than what stood on it"
                };
                self.skyline.push_news(tick, format!("{name} sold to a developer and coming down: {why}"), pos, Some(bid));
            }
            return true;
        }
        if !self.buildings.contains_key(bid) {
            return false;
        }
        // Notice given today or still running: the deal waits for it.
        // The sums no longer work: the offer is off.
        if step != super::growth::DealStep::Waiting {
            self.withdraw_notice(bid);
            self.buildings[bid].redev_offer = None;
            self.estate.stats.redev_lapsed_total += 1;
        }
        false
    }
}
