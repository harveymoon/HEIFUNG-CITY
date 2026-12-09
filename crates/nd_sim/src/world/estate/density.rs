//! [land] Pressure: how busy each part of town is, and the floors it
//! justifies.

use super::*;

impl World {
    /// Every hour: people present and moving in each cell, and the share of
    /// cars standing, folded into the running averages.
    pub(in crate::world) fn hourly_pressure(&mut self) {
        if !self.estate.pressure.ready() {
            self.estate.pressure = Pressure::new(self.grid_half(crate::estate::PRESSURE_CELL));
        }
        let p = &self.estate.pressure;
        let cells = p.value.len();
        let mut present = vec![0.0f32; cells];
        let mut cars = vec![0.0f32; cells];
        let mut stalled = vec![0.0f32; cells];
        // [pt-growth] Street life: everyone out on foot.
        let mut foot = vec![0.0f32; cells];
        for c in self.citizens.values() {
            if let Some(i) = p.index(c.pos) {
                present[i] += 1.0;
                // Walking or cycling through counts again: movement.
                if matches!(c.activity, Activity::Traveling { .. }) {
                    present[i] += 1.0;
                }
                // (Not the homeless at their camps: a camp is not a high street.)
                if c.home.is_some() && matches!(c.activity, Activity::Traveling { .. } | Activity::Idle | Activity::Sitting { .. } | Activity::Waiting { .. }) {
                    foot[i] += 1.0;
                }
            }
        }
        // Visitors out sightseeing are street life too.
        for t in self.tourism.tourists.values().filter(|t| t.is_visible()) {
            if let Some(i) = p.index(t.pos) {
                foot[i] += 1.0;
            }
        }
        for car in self.traffic.cars.values() {
            if let Some(i) = p.index(car.pos) {
                present[i] += 1.0;
                cars[i] += 1.0;
                if car.v < 0.5 {
                    stalled[i] += 1.0;
                }
            }
        }
        let share: Vec<f32> = cars.iter().zip(&stalled).map(|(c, s)| if *c > 0.0 { s / c } else { 0.0 }).collect();
        self.estate.pressure.sample(&present, &share);
        self.estate.pressure.sample_foot(&foot);
    }

    /// Daily: how well each cell moves people. Bus stops within 300 m and a
    /// station or metro entrance within 600 m raise it; cars standing in
    /// traffic lower it. Building height follows (`Pressure::floors_at`).
    pub(in crate::world) fn daily_mobility(&mut self) {
        if !self.estate.pressure.ready() {
            return;
        }
        let stops: Vec<Vec2> = self.transit.routes.values().flat_map(|r| r.stops.iter().map(|s| s.pos)).collect();
        let stations: Vec<Vec2> = self
            .buildings
            .values()
            .filter(|b| b.operating() && (b.metro || b.rail.as_ref().is_some_and(|l| l.kind != RailFacility::FreightYard)))
            .filter_map(|b| self.lots.get(b.lot).map(|l| l.center))
            .collect();
        let p = &mut self.estate.pressure;
        for i in 0..p.value.len() {
            let c = p.cell_center(i);
            let bus = (stops.iter().filter(|s| s.distance(c) < 300.0).count() as f32 / 3.0).min(1.0);
            let rail = if stations.iter().any(|s| s.distance(c) < 600.0) { 1.0 } else { 0.0 };
            let transit = 0.5 * bus + 0.5 * rail;
            p.mobility[i] = (0.8 + 0.5 * transit - 0.6 * p.congestion[i]).clamp(0.5, 1.5);
        }
    }

    /// [r25-dense] Once a day, before the land market: who lives on each
    /// 64 m cell (residents, homes, their room, Low homes and the
    /// households in them; `estate::BlockCell`). One pass over the
    /// buildings, no draws. Density is the people living on a block, not
    /// the people passing (Harvey's answer 2).
    pub(in crate::world) fn daily_density(&mut self) {
        if !self.estate.pressure.ready() {
            return;
        }
        let p = &self.estate.pressure;
        let mut cells: Vec<[u32; 5]> = vec![[0; 5]; p.value.len()];
        for b in self.buildings.values() {
            if b.land_use != LandUse::Residential || b.homes == 0 || b.construction.is_some() || b.is_tenant() {
                continue;
            }
            let Some(i) = self.lots.get(b.lot).and_then(|l| p.index(l.center)) else { continue };
            let c = &mut cells[i];
            c[crate::estate::BLOCK_RESIDENTS] += b.residents.len() as u32;
            c[crate::estate::BLOCK_HOMES] += b.homes as u32;
            c[crate::estate::BLOCK_ROOM] += (b.homes as f32 * b.room_per_home()).round() as u32;
            if b.tier == Tier::Low {
                c[crate::estate::BLOCK_LOW_HOMES] += b.homes as u32;
                c[crate::estate::BLOCK_LOW_TAKEN] += b.households.len().min(b.homes as usize) as u32;
            }
        }
        let sat = |x: u32| x.min(u16::MAX as u32) as u16;
        self.estate.pressure.blocks = cells.into_iter().map(|c| [sat(c[0]), sat(c[1]), sat(c[2]), sat(c[3]), sat(c[4])]).collect();
    }

    /// [r25-dense] (Harvey's answer 5) Once a day: a cheap block of homes
    /// within `TOWER_SHADOW_M` of a tower, outside the Walled Quarter and
    /// the Shantytown, is no longer drawn in a bottom-tier style: its
    /// landlord refaces it (the Stacks beside Kalexa Tower were there
    /// before the tower; under the land market they would stand for
    /// years). A home built of real boxes is reclad: its boxes go back to
    /// the yards (`salvage_home`) and it stands on as a walk-up with the
    /// same homes and tenants (the fix pass: Marrow Block, three floors of
    /// boxes beside Kalexa Tower, stood for 30 days). Returns how many
    /// were refaced.
    pub(in crate::world) fn reface_by_towers(&mut self) -> usize {
        let towers = self.tower_spots();
        if towers.is_empty() {
            return 0;
        }
        let mut ids: Vec<BuildingId> = Vec::new();
        for (id, b) in self.buildings.iter() {
            let boxes = self.containers.homes.get(&id).map(|h| h.done);
            if (b.prime_site && boxes.is_none()) || boxes == Some(false) || b.land_use != LandUse::Residential || b.tier != Tier::Low || b.plot.tower.is_some() || b.is_tenant() || self.estate.holdouts.contains_key(&id) {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            if !towers.iter().any(|(t, p)| *t != id && p.distance(l.center) <= super::TOWER_SHADOW_M) || self.stacks_quarter(b.lot, b.look) {
                continue;
            }
            ids.push(id);
        }
        for id in &ids {
            if self.containers.homes.contains_key(id) {
                self.salvage_home(*id);
                self.estate.stats.box_homes_reclad_total += 1;
            }
            self.buildings[*id].prime_site = true;
            self.events.push(SimEvent::BuildingChanged(*id));
        }
        ids.len()
    }

    /// [r25-dense] How the block at `p` is lived in (`None` before the
    /// first midnight count).
    pub fn block_density_at(&self, p: Vec2) -> Option<crate::estate::BlockDensity> {
        self.estate.pressure.block_at(p)
    }

    /// [r25-dense] ... the block a lot stands on.
    pub fn lot_block(&self, lot: LotId) -> Option<crate::estate::BlockDensity> {
        self.lots.get(lot).and_then(|l| self.estate.pressure.block_at(l.center))
    }

    /// [r25-dense] ... the block of a lot given.
    pub fn lot_block_at(&self, lot: &Lot) -> Option<crate::estate::BlockDensity> {
        self.estate.pressure.block_at(lot.center)
    }

    /// [r25-dense] The block `lot` stands on is dense, mostly cheap homes,
    /// and those full: it stays cheap (Harvey's answer 3). Its rebuilds,
    /// refits and district looks keep the Low tier; it gets denser instead
    /// (split flats, rooftop storeys).
    pub fn keeps_cheap(&self, lot: LotId) -> bool {
        self.lot_block(lot).is_some_and(|d| d.dense_poor_full())
    }

    /// [r25-dense] The Walled Quarter and the Shantytown: by their looks
    /// (Kowloon, Patchwork) or their stories. Their Stacks may stand on
    /// any block, and grow into denser types there (answer 5).
    pub fn stacks_quarter(&self, lot: LotId, look: Option<crate::districts::Look>) -> bool {
        use crate::districts::Look;
        // [r25-stories] the stories whose table row says `self_built`
        matches!(look, Some(Look::Kowloon | Look::Patchwork)) || self.district_of_lot(lot).and_then(|d| d.story).is_some_and(|s| s.def().factors.self_built)
    }

    /// [r25-dense] (Harvey's answer 5) May a building going up on `lot`
    /// (with the district look `look`) be drawn in a bottom-tier style
    /// (the Stacks, shacks, trailers, huts, the slum family)? Only on a
    /// low-density block, on land under `SLUM_MAX_LAND_VALUE` (Harvey's
    /// flag 10: never on high-value land; the fix pass: an empty or new
    /// block downtown counts as low density, and got the Stacks again),
    /// and not within `TOWER_SHADOW_M` of a tower; or anywhere in the
    /// Walled Quarter and the Shantytown. Before the first midnight count,
    /// by land value alone, as r25-tall did.
    pub fn slum_look_allowed(&self, lot: LotId, look: Option<crate::districts::Look>, value: f32) -> bool {
        if self.stacks_quarter(lot, look) {
            return true;
        }
        let Some(l) = self.lots.get(lot) else { return true };
        if self.tower_spots().iter().any(|(_, p)| p.distance(l.center) <= super::TOWER_SHADOW_M) {
            return false;
        }
        value < crate::buildings::SLUM_MAX_LAND_VALUE && self.lot_block(lot).is_none_or(|d| d.low_density())
    }

    /// [r25-dense] The tier a district look builds at on `lot`: as
    /// `Look::tier`, but the Walled Quarter's and the Shantytown's looks
    /// (Kowloon, Patchwork) keep the Low tier on dear land where the block
    /// is dense, cheap and full (they built Mid there: even the Walled
    /// Quarter could not keep cheap homes on dear land). Their cheap
    /// blocks grow denser instead (`daily_split`), never torn down for a
    /// dearer tier (Harvey's answer 5). [r25-dense fix pass] Only there, as
    /// the brief asked: on any counted block (an empty one too) the two
    /// quarters built every new block of homes cheap, three flats a floor
    /// where main built two, and the island's cheap homes stood a fifth
    /// empty (its rents fell 10% under main's).
    pub fn look_tier_at(&self, look: crate::districts::Look, tier: Tier, lot: LotId) -> Tier {
        use crate::districts::Look;
        // [r34-offroad] No look builds above Low on a gravel road or dirt
        // track (with no look, `lot_value`'s cap keeps it Low).
        if self.lot_on_track(lot) {
            return Tier::Low;
        }
        if matches!(look, Look::Kowloon | Look::Patchwork) && self.lot_block(lot).is_some_and(|d| d.dense_poor_full()) {
            return Tier::Low;
        }
        look.tier(tier)
    }

    /// [r25-dense] Homes `bid` would hold rebuilt at `tier` with `floors`
    /// (its plots as they are).
    pub fn homes_if_rebuilt(&self, bid: BuildingId, tier: Tier, floors: u8) -> u16 {
        let Some(b) = self.buildings.get(bid) else { return 0 };
        let mut n = b.clone();
        n.tier = tier;
        n.floors = floors.max(1);
        n.construction = None;
        n.demolition = None;
        n.split = 0;
        n.rooftop = 0;
        n.recompute_capacity();
        n.homes
    }

    /// [r25-dense] (Harvey's answer 3) The tier a block of homes is rebuilt
    /// at: `tier`, or lower, so that the new building holds at least as
    /// many homes as the old (no net loss): every home it has, taken or
    /// free, on any block (the review's fix pass: counting only the
    /// lived-in ones let a half-empty cheap block become fewer, dearer
    /// flats). On a dense, full, cheap block the Low tier. `None`: no tier
    /// keeps the homes at `floors` (the rebuild waits).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn rebuild_tier_keeping_homes(&self, bid: BuildingId, tier: Tier, floors: u8) -> Option<Tier> {
        let b = self.buildings.get(bid)?;
        if b.land_use != LandUse::Residential {
            return Some(tier);
        }
        let mut t = if self.keeps_cheap(b.lot) && b.tier == Tier::Low { Tier::Low } else { tier };
        let old = b.homes;
        loop {
            if self.homes_if_rebuilt(bid, t, floors) >= old {
                return Some(t);
            }
            if t == Tier::Low {
                return None;
            }
            t = t.down();
        }
    }

    /// [r25-dense fix pass] As [`World::rebuild_tier_keeping_homes`], but
    /// a developer may build higher, up to `cap` floors, to keep the homes
    /// at the dearer tier (a one-storey row of six cheap homes on dear land
    /// becomes six floors of dear flats, not two). The tier and floors, or
    /// `None` when no tier keeps the homes within `cap`.
    pub fn rebuild_keeping_homes(&self, bid: BuildingId, tier: Tier, floors: u8, cap: u8) -> Option<(Tier, u8)> {
        let b = self.buildings.get(bid)?;
        if b.land_use != LandUse::Residential {
            return Some((tier, floors));
        }
        let old = b.homes;
        let mut t = if self.keeps_cheap(b.lot) && b.tier == Tier::Low { Tier::Low } else { tier };
        loop {
            let at = self.homes_if_rebuilt(bid, t, floors);
            if at >= old {
                return Some((t, floors));
            }
            // Homes grow with the floors: the floors that would hold them.
            let per = (at as f32 / floors.max(1) as f32).max(0.5);
            let need = (old as f32 / per).ceil().min(255.0) as u8;
            if need > floors && need <= cap && self.homes_if_rebuilt(bid, t, need) >= old {
                return Some((t, need));
            }
            if t == Tier::Low {
                return None;
            }
            t = t.down();
        }
    }

    /// [pt-growth] The land density score at `p` (people present and out
    /// on foot, smoothed): what developers build to, and the Land density
    /// map layer.
    pub fn land_density_at(&self, p: Vec2) -> f32 {
        self.estate.pressure.density_at(p)
    }

    /// Does pressure cap heights yet? Measured at least once, in a town of
    /// `PRESSURE_MIN_POP` people.
    pub fn pressure_active(&self) -> bool {
        let p = &self.estate.pressure;
        p.samples > 0 && (p.always || self.citizens.len() >= PRESSURE_MIN_POP)
    }

    /// Floors the pressure on a lot justifies (two where it is quiet), held
    /// to `NIMBY_HEIGHT_CAP` inside a billionaire's NIMBY radius.
    pub fn pressure_floors(&self, lot_id: LotId) -> u8 {
        let Some(lot) = self.lots.get(lot_id) else { return PRESSURE_MAX_FLOORS };
        let f = self.estate.pressure.floors_at(lot.center);
        if self.estate.in_nimby(lot.center) {
            f.min(NIMBY_HEIGHT_CAP)
        } else {
            f
        }
    }
}
