//! [r25-dense] How a crowded cheap block gets denser without being torn
//! down (Harvey's answers 4 and 5, 2026-12-01): landlords split full
//! blocks' flats smaller where cheap homes are short (a Low floor holds 3,
//! then 4, then 6 homes; each cheaper, dearer a m², as Hong Kong's
//! subdivided flats) and join them again, slowly, when they are not; full
//! cheap blocks on dense blocks get one or two rooftop storeys where the
//! height limit allows; and in the Walled Quarter and the Shantytown the
//! low cheap blocks (the Stacks among them) stack up into taller, denser
//! ones instead of being cleared for a dearer tier.
//!
//! The cheapest step first: split, then add floors; a rebuild at the same
//! tier is the land market's (`redevelopment_pressure`), at its slow rate.
//! Draws are hashes of the city's seed, the building and the day (no world
//! random numbers).

use super::*;
use slotmap::Key;

/// Chance a game day that the landlord of a full block splits its flats a
/// step further, while cheap homes are short and the block is dense.
pub const SPLIT_CHANCE: f32 = 0.06;
/// Chance a game day that a split block is joined back a step, once cheap
/// homes are no longer short and it has the free homes to lose.
pub const UNSPLIT_CHANCE: f32 = 0.02;
/// Chance a game day of a rooftop storey on a full cheap block on a dense
/// block (where cheap homes are short or the block stays cheap).
pub const ROOFTOP_CHANCE: f32 = 0.03;
/// Rooftop storeys at most.
pub const ROOFTOP_MAX: u8 = 2;
/// In the Walled Quarter and the Shantytown a full cheap block of this
/// many floors or fewer on a dense block stacks up (the Stacks first).
pub const STACK_UP_FLOORS: u8 = 6;
/// ... a game day's chance, and the floors it may rise over the street's
/// cap there (the Walled City's blocks stood far over their neighbours).
pub const STACK_UP_CHANCE: f32 = 0.05;
pub const STACK_UP_OVER_CAP: u8 = 4;
/// Buildings changed a day at most, per this many buildings in town.
pub const DENSIFY_IN_PLACE_PER: usize = 150;

impl World {
    /// Is `b` a block of homes whose landlord may split or add to it?
    fn split_candidate(&self, b: &Building) -> bool {
        b.land_use == LandUse::Residential
            && b.tier < Tier::High
            && b.floors >= 2
            && b.operating()
            && b.construction.is_none()
            && b.demolition.is_none()
            && b.is_grown()
            && !b.is_tenant()
            && b.notice_until.is_none()
            && b.redev_offer.is_none()
            && b.plot.form.is_none_or(|f| !f.owner_occupied() && f != Form::Tower && f != Form::MegaBlock)
            && b.plot.tower.is_none()
            && b.plot.megablock.is_none()
    }

    /// Once a day, after the block count: split, join, rooftop storeys and
    /// the Walled Quarter's and the Shantytown's stacking up.
    pub(in crate::world) fn daily_split(&mut self) {
        if self.estate.pressure.blocks.is_empty() {
            return;
        }
        let short = self.short_of_cheap_homes_now();
        let today = self.clock.day();
        let seed = self.stream_seed(Stream::Estate) ^ 0x5B11_7F1A;
        let max = 1 + self.buildings.len() / DENSIFY_IN_PLACE_PER;
        let mut done = 0;
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for bid in ids {
            if done >= max {
                break;
            }
            let draw = crate::hash::hash01(seed, bid.data().as_ffi(), today);
            if draw >= SPLIT_CHANCE.max(UNSPLIT_CHANCE).max(ROOFTOP_CHANCE).max(STACK_UP_CHANCE) {
                continue;
            }
            let b = &self.buildings[bid];
            if !self.split_candidate(b) {
                continue;
            }
            let Some(block) = self.lot_block(b.lot) else { continue };
            let full = b.homes > 0 && b.households.len() >= b.homes as usize;
            let quarter = self.stacks_quarter(b.lot, b.look);
            let keeps = b.tier == Tier::Low && block.dense_poor_full();
            // 1. Split a full block's flats where cheap homes are short.
            if full && short && block.dense() && b.split < 2 && draw < SPLIT_CHANCE {
                self.set_split(bid, b.split + 1);
                self.estate.stats.splits_total += 1;
                done += 1;
                continue;
            }
            // 2. Join them again, slowly, once they are not short and the
            // homes to lose stand free (nobody is put out).
            if b.split > 0 && !short && draw < UNSPLIT_CHANCE {
                let lose = b.homes.saturating_sub(self.homes_at_split(bid, b.split - 1));
                if b.free_homes() >= lose {
                    self.set_split(bid, b.split - 1);
                    self.estate.stats.unsplits_total += 1;
                    done += 1;
                }
                continue;
            }
            // 3. In the Walled Quarter and the Shantytown low cheap blocks
            // stack up on a dense block (the Stacks grow into walled-city
            // blocks), over the street's cap.
            if quarter && b.tier == Tier::Low && full && block.dense() && b.floors <= STACK_UP_FLOORS && draw < STACK_UP_CHANCE {
                let cap = self.height_cap(b.lot).saturating_add(STACK_UP_OVER_CAP).min(self.rebuild_floor_cap(bid));
                if b.floors < cap {
                    let add = (cap - b.floors).min(2);
                    self.add_rooftop(bid, add, true);
                    self.estate.stats.stacks_grown_total += 1;
                    done += 1;
                    continue;
                }
            }
            // 4. A rooftop storey (or two) on a full cheap block on a dense
            // block, where the height limit allows.
            if b.tier == Tier::Low && full && block.dense() && (short || keeps) && b.rooftop < ROOFTOP_MAX && draw < ROOFTOP_CHANCE {
                let cap = self.height_cap(b.lot).max(b.floors).min(self.rebuild_floor_cap(bid).max(b.floors));
                let limit = self.height_limit_at(b.lot).map(|m| (m / crate::towers::FLOOR_M[LandUse::Residential.index()]).floor() as u8);
                if b.floors < cap.saturating_add(1) && limit.is_none_or(|l| b.floors < l) {
                    self.add_rooftop(bid, 1, false);
                    self.estate.stats.rooftops_total += 1;
                    done += 1;
                }
            }
        }
    }

    /// Homes `bid` holds at `split` (its floors as they are).
    fn homes_at_split(&self, bid: BuildingId, split: u8) -> u16 {
        let mut n = self.buildings[bid].clone();
        n.split = split;
        n.recompute_capacity();
        n.homes
    }

    /// Split (or join) `bid`'s flats to `split`: homes, rent and the drawn
    /// look follow; tenants stay.
    pub fn set_split(&mut self, bid: BuildingId, split: u8) {
        let Some(b) = self.buildings.get(bid) else { return };
        let value = self.lot_value(b.lot);
        let (tick, pos, name, was) = (self.clock.tick, self.lots.get(b.lot).map(|l| l.center).unwrap_or_default(), b.name.clone(), b.homes_per_floor());
        let b = &mut self.buildings[bid];
        let up = split > b.split;
        b.split = split.min(2);
        b.recompute_capacity();
        b.update_rent(value);
        let now = b.homes_per_floor();
        self.events.push(SimEvent::BuildingChanged(bid));
        if up {
            self.skyline.push_news(tick, format!("{name}'s landlord splits its flats: {now} a floor where there were {was}"), pos, Some(bid));
        }
    }

    /// `add` storeys on `bid`'s roof (`stacked`: the Walled Quarter's
    /// stacking up, else rooftop storeys counted in `rooftop`); its
    /// tenants stay, new homes are let.
    pub fn add_rooftop(&mut self, bid: BuildingId, add: u8, stacked: bool) {
        let Some(b) = self.buildings.get(bid) else { return };
        let value = self.lot_value(b.lot);
        let b = &mut self.buildings[bid];
        b.floors = b.floors.saturating_add(add);
        if !stacked {
            b.rooftop = b.rooftop.saturating_add(add);
        }
        b.recompute_capacity();
        b.update_rent(value);
        self.events.push(SimEvent::BuildingChanged(bid));
    }
}
