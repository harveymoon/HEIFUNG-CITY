//! Parking businesses. Where cars park and how drivers look for a space
//! is the car lifecycle's (`world/cars/`): a car keeps its space until it
//! drives off, so a lot's occupancy is the cars standing in it.

use super::*;

impl World {
    /// [parking] Put down a parking lot the city runs (the Buildings tool,
    /// Transit): on any lot with a street, buying out what grew there; its
    /// size sets the spaces and the look, the fee starts at the default
    /// (`set_parking_price` changes it) and goes to the treasury.
    pub fn build_city_parking(&mut self, lot_id: LotId, size: crate::enforcement::LotSize) -> Result<BuildingId, String> {
        let what = crate::services::Placeable::ParkingLot(size);
        if let Some(problem) = self.placement_problem(what, lot_id) {
            return Err(problem);
        }
        // [parking-fit] Next to one of the city's own lots of the same kind:
        // the plot joins it, and pays for the ground it adds.
        if let Some(next) = self.city_parking_beside(lot_id, size) {
            return self.extend_city_parking(next, lot_id);
        }
        let area = self.lots[lot_id].area();
        let cost = size.cost_for(area);
        if self.economy.treasury < cost {
            return Err(format!("the treasury has {:.0}; {} on {:.0} m² costs {:.0}", self.economy.treasury, crate::names::a(size.label()), area, cost));
        }
        self.take_over_lot(lot_id, size.label())?;
        // [free-placement] The city's own lot: out of the zone.
        self.take_for_city(lot_id);
        self.economy.debit_item(Flow::Construction, cost, Item::Named(size.label().to_string()));
        let n = self.fresh_seed() % 90 + 1;
        let name = match size {
            crate::enforcement::LotSize::Small => format!("City Lot {n}"),
            crate::enforcement::LotSize::Large => format!("City Parking {n}"),
            crate::enforcement::LotSize::MultiStorey => format!("City Car Park {n}"),
        };
        let price = size.default_price();
        let jobs = size.jobs_for(area);
        let bz = Business::new(BusinessKind::Parking, jobs);
        // [parking] A surface lot has the bays its parcel fits (as drawn);
        // [parking-fit] a car park its decks' spaces, by the plot's area.
        let capacity = self.city_lot_spaces(size, lot_id);
        let id = self.place_special(lot_id, name, jobs, capacity, |b| {
            b.tier = Tier::Mid;
            b.floors = size.floors();
            b.put_business(Some(bz));
            b.parking_price = price;
            b.city_parking = true;
            // [free-placement] Its own use (the ground is the city's).
            b.land_use = LandUse::Commercial;
        });
        self.vehicles.city_lots.insert(id, crate::enforcement::CityLot { size, price, area });
        // [r19-civic] It goes up as a building site first.
        self.start_civic_site(id);
        Ok(id)
    }

    /// Spaces in a city lot of `size` on `lot_id`: a surface lot the bays
    /// drawn on its ground (`parking_layout`), a car park its decks by the
    /// plot's area.
    pub(super) fn city_lot_spaces(&self, size: crate::enforcement::LotSize, lot_id: LotId) -> u16 {
        match self.lots.get(lot_id) {
            Some(l) if size.surface() => crate::parking_layout::surface_capacity(l).max(1),
            Some(l) => size.capacity_for(l.area()),
            None => size.capacity(),
        }
    }

    /// [parking-fit] One of the city's own parking lots of the same kind
    /// (surface, or decks) sharing a boundary with `lot_id`, whose ground
    /// and the plot's join into one piece.
    pub(super) fn city_parking_beside(&self, lot_id: LotId, size: crate::enforcement::LotSize) -> Option<BuildingId> {
        let lot = self.lots.get(lot_id)?;
        let mut ids: Vec<BuildingId> = self.vehicles.city_lots.iter().filter(|(_, c)| c.size.surface() == size.surface()).map(|(b, _)| *b).collect();
        ids.sort();
        ids.into_iter().find(|&b| {
            let Some(other) = self.buildings.get(b).filter(|x| x.demolition.is_none()).and_then(|x| self.lots.get(x.lot)) else { return false };
            if other.center.distance(lot.center) > 200.0 {
                return false;
            }
            let Some(o) = join_plots(&other.polygon, &lot.polygon) else { return false };
            let shared = (crate::geom::perimeter(&other.polygon) + crate::geom::perimeter(&lot.polygon) - crate::geom::perimeter(&o)) * 0.5;
            shared >= 4.0 && crate::geom::polygon_area(&o).abs() > other.area() + lot.area() * 0.9
        })
    }

    /// [parking-fit] Grow the city's lot `b` over the plot `lot_id` next to
    /// it: whatever stood there is bought out and cleared, the ground joins
    /// the lot (and its spaces, jobs and upkeep grow with it), and the city
    /// pays for the added area.
    pub(super) fn extend_city_parking(&mut self, b: BuildingId, lot_id: LotId) -> Result<BuildingId, String> {
        let size = self.vehicles.city_lots.get(&b).map(|c| c.size).ok_or("not a parking lot the city runs")?;
        let home = self.buildings.get(b).map(|x| x.lot).ok_or("no such building")?;
        let outline = join_plots(&self.lots[home].polygon, &self.lots[lot_id].polygon).ok_or("the plots do not join")?;
        let added = self.lots[lot_id].area();
        let cost = size.cost_for(added);
        if self.economy.treasury < cost {
            return Err(format!("the treasury has {:.0}; {:.0} m² more of {} costs {:.0}", self.economy.treasury, added, size.label(), cost));
        }
        if let Some(old) = self.lots[lot_id].building {
            self.take_over_lot(lot_id, size.label())?;
            if self.buildings.get(old).is_some_and(|x| x.demolition.is_some()) {
                self.finish_demolition(old);
            }
            if self.lots.get(lot_id).is_some_and(|l| l.building.is_some()) {
                return Err("the plot could not be cleared".into());
            }
        }
        self.economy.debit_item(Flow::Construction, cost, Item::Named(size.label().to_string()));
        self.lots.remove(lot_id);
        for p in self.parcels.parcels.iter_mut().filter(|p| p.lot == Some(lot_id)) {
            p.lot = Some(home);
            p.land_use = Some(LandUse::Civic);
        }
        let roads = &self.roads;
        let l = &mut self.lots[home];
        l.polygon = outline;
        l.center = crate::zoning::inner_center(&l.polygon);
        super::plan::refresh_lot_roads(l, roads, true);
        let area = l.area();
        if let Some(z) = self.zones.get_mut(l.zone) {
            z.polygon = l.polygon.clone();
        }
        if let Some(c) = self.vehicles.city_lots.get_mut(&b) {
            c.area = area;
        }
        let spaces = self.city_lot_spaces(size, home);
        if let Some(x) = self.buildings.get_mut(b) {
            x.parking_capacity = spaces;
            x.jobs = size.jobs_for(area);
        }
        self.rebuild_walk();
        self.events.push(SimEvent::LotsChanged);
        self.events.push(SimEvent::BuildingChanged(b));
        Ok(b)
    }

    /// Open a parking business on a vacant lot: a surface lot where land is
    /// cheap, a multi-storey car park in the middle. The cheapest business
    /// there is: two to four jobs and a little float.
    pub fn build_parking(&mut self, lot_id: LotId) -> Option<BuildingId> {
        self.build_parking_for(lot_id, false)
    }

    /// [r40-parking] The decks a parking business would build on `lot_id`
    /// (0: a surface lot), as the range it picks from, or `None` when fewer
    /// than [`PARKING_MIN_SPACES`] fit. The one rule for the kind of parking:
    /// a garage on dear ground ([r18-parking] downtown, a tall one) or on a
    /// big plot of middling ground; and where drivers circle hard
    /// (`pressing`), a garage of a few decks on any plot of at least
    /// [`PRESSING_GARAGE_AREA`], cheap ground too, so a small plot near the
    /// trouble still gives spaces worth having. [r4-decks] Under a raised
    /// road it has the decks that fit.
    pub fn parking_plan(&self, lot_id: LotId, pressing: bool) -> Option<std::ops::RangeInclusive<u8>> {
        let lot = self.lots.get(lot_id)?;
        let area = lot.area();
        let tier = Tier::for_land_value(self.land_value.at(lot.center));
        let surface = crate::parking_layout::surface_capacity(lot);
        let decks: (u8, u8) = match tier {
            Tier::High if area > 300.0 => (4, 7),
            Tier::Mid if area > 500.0 => (3, 5),
            _ if pressing && area >= PRESSING_GARAGE_AREA => match tier {
                Tier::Low => (2, 3),
                _ => (3, 4),
            },
            _ => (0, 0),
        };
        let decks = self.deck_cap(lot_id).map_or(decks, |cap| (decks.0.min(cap), decks.1.min(cap)));
        let least = if decks.0 == 0 { surface } else { Self::garage_spaces(area, decks.0) };
        (least >= PARKING_MIN_SPACES).then_some(decks.0..=decks.1)
    }

    /// Spaces in a garage of `decks` decks on a plot of `area` m².
    fn garage_spaces(area: f32, decks: u8) -> u16 {
        ((area / 32.0) as u16) * decks as u16
    }

    /// [r40-parking] `build_parking`, where drivers circle hard (`pressing`,
    /// see `parking_plan`) or not.
    pub(super) fn build_parking_for(&mut self, lot_id: LotId, pressing: bool) -> Option<BuildingId> {
        // [review] Not on a plot an owner bought, nor on rubble.
        if !self.lot_free_for(lot_id, SiteRule::STREET) {
            return None;
        }
        let plan = self.parking_plan(lot_id, pressing)?;
        let lot = self.lots.get(lot_id)?;
        let area = lot.area();
        let value = self.land_value.at(lot.center);
        let tier = Tier::for_land_value(value);
        let floors: u8 = if plan.start() == plan.end() { *plan.start() } else { self.rng.random_range(plan) };
        // [parking] A surface lot has the bays its parcel fits (as drawn).
        let capacity = if floors == 0 { crate::parking_layout::surface_capacity(lot) } else { Self::garage_spaces(area, floors) };
        let name = if floors == 0 { format!("Lot {}", self.rng.random_range(1..99)) } else { format!("ParkHaus {}", self.rng.random_range(1..40)) };
        let jobs = if floors == 0 { 2 } else { 4 };
        let mut bz = Business::new(BusinessKind::Parking, jobs);
        bz.money = 80.0;
        Some(self.place_special(lot_id, name, jobs, capacity, |b| {
            // A surface lot is no building at all; a ParkHaus is a cheap one
            // ([r40-parking] but a building: a bottom-tier one is drawn as
            // a surface lot).
            b.tier = if floors > 0 { tier.max(Tier::Mid) } else { tier };
            b.floors = floors;
            b.put_business(Some(bz));
            b.parking_price = Self::parking_base_price(tier, value);
        }))
    }

    /// [r40-parking] A surface lot near `at` to raise into a garage where it
    /// presses hard: a parking business's (not the city's, nor one a
    /// building keeps for itself), open, full at its busiest today, not
    /// opened or raised these two days, whose plot takes a garage
    /// (`parking_plan`) of at least twice its spaces; the nearest, and none
    /// while a lot near the spot opened or was raised these two days.
    pub(super) fn parking_to_raise_near(&self, at: Vec2) -> Option<BuildingId> {
        let tick = self.clock.tick;
        let fresh = |b: &Building| tick.saturating_sub(b.built_tick) < 2 * 1440;
        let paid = |id: BuildingId, b: &Building| b.is_parking() && !self.vehicles.market.is_private(id) && !self.vehicles.city_lots.contains_key(&id);
        let near = |b: &Building, r: f32| self.lots.get(b.lot).is_some_and(|l| l.center.distance(at) <= r);
        if self.buildings.iter().any(|(id, b)| paid(id, b) && fresh(b) && near(b, PARKING_SPACING)) {
            return None;
        }
        self.buildings
            .iter()
            .filter(|(id, b)| paid(*id, b) && b.floors == 0 && b.operating() && b.construction.is_none() && !fresh(b) && near(b, 220.0))
            .filter(|(_, b)| b.business().is_some_and(|z| !z.closed) && b.parking_capacity > 0 && b.parking_peak.max(b.parking_used) as f32 >= b.parking_capacity as f32 * PARKING_FULL)
            .filter(|(_, b)| self.parking_plan(b.lot, true).is_some_and(|d| *d.start() > 0 && Self::garage_spaces(self.lots[b.lot].area(), *d.start()) >= b.parking_capacity * 2))
            .map(|(id, b)| (self.lots[b.lot].center.distance(at), id))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    /// [r40-parking] Raise surface lot `bid` into a garage of the decks its
    /// plot takes where it presses hard (`parking_plan`): the cars in it
    /// stay, the spaces and staff grow, and it counts as new for the
    /// spacing of new lots. The business pays the building work from its
    /// money; what it lacks an investor from out of town puts in.
    /// (Harvey: "can businesses build multi story lots also?")
    pub(super) fn raise_parking(&mut self, bid: BuildingId, circling: u32) -> bool {
        let Some(lot_id) = self.buildings.get(bid).map(|b| b.lot) else { return false };
        let Some(plan) = self.parking_plan(lot_id, true).filter(|d| *d.start() > 0) else { return false };
        let floors: u8 = if plan.start() == plan.end() { *plan.start() } else { self.rng.random_range(plan) };
        let area = self.lots[lot_id].area();
        let cost = PARKING_CAR_PARK_COST;
        if self.business_account(bid).is_some() {
            let has = self.buildings[bid].business().map_or(0.0, |z| z.money).max(0.0);
            if has < cost {
                self.transfer(Account::Outside, Account::Business(bid), cost - has, Kind::Investment);
            }
            self.transfer(Account::Business(bid), Account::Outside, cost, Kind::Building);
        }
        let tick = self.clock.tick;
        let b = &mut self.buildings[bid];
        b.floors = floors;
        // A garage is a building, however cheap the ground (a bottom-tier
        // one is drawn as a surface lot).
        b.tier = b.tier.max(Tier::Mid);
        b.parking_capacity = Self::garage_spaces(area, floors);
        b.jobs = b.jobs.max(4);
        b.built_tick = tick;
        b.seed = b.seed.wrapping_add(1);
        if let Some(z) = b.business_mut() {
            z.origin = Some(format!("Raised from a surface lot into a garage where drivers were circling for a space ({circling} today)."));
        }
        let (name, pos) = (b.name.clone(), self.lots[lot_id].center);
        self.social.push_news(tick, format!("🅿 {name} is building decks where drivers circle for a space."), pos, None);
        self.events.push(SimEvent::BuildingChanged(bid));
        self.economy.parking_opened_total += 1;
        self.vehicles.market.met_near(pos);
        self.vehicles.market.stats.garages_raised_total += 1;
        true
    }

    /// [parking-market] The fee a parking business starts at on its land:
    /// by tier and land value. [r18-parking] Priced by location like LA's
    /// lots: on cheap ground about 2.7, on middling ground about 6, on the
    /// dearest downtown ground about 20 (it was 3.9 to 4.7 for any lot,
    /// as a lot is never above the middle tier). The tier no longer
    /// counts: the land says it all.
    pub fn parking_base_price(_tier: Tier, value: f32) -> f32 {
        3.0 * (0.6 + value) * (1.0 + PARKING_DOWNTOWN * ((value - Tier::MID_FROM) / (1.0 - Tier::MID_FROM)).max(0.0))
    }

    /// [r18-parking] Where the parking businesses open to anyone with a
    /// space free are (their plot centres). [r19-fix4] (NR6) Gathered once
    /// for a pass that asks for many places (`fetch_far_cars`), instead of
    /// a scan of every building for each car (was `paid_space_near`).
    pub(in crate::world) fn open_paid_lots(&self) -> Vec<Vec2> {
        self.buildings.iter().filter(|(id, b)| b.is_parking() && self.lot_open(*id)).filter_map(|(_, b)| self.lots.get(b.lot).map(|l| l.center)).collect()
    }

    /// [r18-parking] Spaces an office, shop or works lets to the public: its
    /// own spaces beyond a quarter kept for its staff and visitors (a
    /// business with a garage sells what stands idle, like the office
    /// garages downtown that take anyone's car by the hour). On Harvey's
    /// day-81 save buildings had 6,628 spaces of their own with 958 used,
    /// while 2,710 cars stood squeezed in on the street.
    pub fn spaces_to_let(&self, b: BuildingId) -> u16 {
        let Some(bld) = self.buildings.get(b) else { return 0 };
        if bld.is_parking() || bld.is_special() || !bld.operating() || bld.homes > 0 || bld.parking_capacity < LET_MIN_SPACES {
            return 0;
        }
        if bld.business().is_none_or(|z| z.closed) {
            return 0;
        }
        let keep = bld.parking_capacity.div_ceil(4);
        bld.parking_capacity.saturating_sub(keep).saturating_sub(bld.parking_used)
    }

    /// [r18-parking] What a space let by a building costs: a little under a
    /// parking business's fee on the same ground.
    pub fn let_price(&self, b: BuildingId) -> f32 {
        let value = self.buildings.get(b).and_then(|x| self.lots.get(x.lot)).map_or(0.4, |l| self.land_value.at(l.center));
        Self::parking_base_price(Tier::Mid, value) * 0.8
    }

    /// [r18-parking] What parking at `b` costs a driver who is not going
    /// there: a parking business's fee or a building's let price.
    pub fn parking_fee_at(&self, b: BuildingId) -> f32 {
        match self.buildings.get(b) {
            Some(x) if x.is_parking() => x.parking_price,
            Some(_) => self.let_price(b),
            None => 0.0,
        }
    }

    /// [parking-market] At midnight every parking business (not the
    /// city's) sets tomorrow's fee by how full it got today: at least
    /// [`PARKING_FULL`] full it charges 15% more (up to 2.5x its base),
    /// under [`PARKING_SLACK`] 10% less (down to 0.6x). A busy lot earns
    /// more, which is what draws others to open near it.
    pub(super) fn reprice_parking(&mut self) {
        let city: Vec<BuildingId> = self.vehicles.city_lots.keys().copied().collect();
        let private = &self.vehicles.market.serves;
        for (id, b) in self.buildings.iter_mut() {
            // [r18-parking] A building's own car park charges nothing.
            if !b.is_parking() || b.parking_capacity == 0 || city.contains(&id) || !b.operating() || private.contains_key(&id) {
                b.parking_peak = 0;
                continue;
            }
            let full = b.parking_peak as f32 / b.parking_capacity as f32;
            // [r37-econ] (audit item 2) The building's own land value (its
            // lot's `lot_value`), not a third reading of the raw grid.
            let value = b.land_value;
            let base = Self::parking_base_price(b.tier, value);
            if full >= PARKING_FULL {
                b.parking_price = (b.parking_price * 1.15).min(base * 2.5);
            } else if full < PARKING_SLACK {
                b.parking_price = (b.parking_price * 0.9).max(base * 0.6);
            }
            // [r18-parking] Never far off what the ground asks (an old lot
            // downtown priced as if anywhere comes up to it).
            b.parking_price = b.parking_price.clamp(base * 0.6, base * 2.5);
            b.parking_peak = 0;
        }
    }

    /// [parking-market] How full parking near `at` got today: spaces taken
    /// at the busiest moment over spaces, in every parking business within
    /// `r` m (`None` with none).
    pub fn parking_fill_near(&self, at: Vec2, r: f32) -> Option<f32> {
        let (mut peak, mut cap) = (0u32, 0u32);
        for (_, b) in self.buildings.iter().filter(|(id, b)| b.is_parking() && b.operating() && b.parking_capacity > 0 && !self.vehicles.market.is_private(*id)) {
            if self.lots.get(b.lot).is_some_and(|l| l.center.distance(at) <= r) {
                peak += b.parking_peak.max(b.parking_used) as u32;
                cap += b.parking_capacity as u32;
            }
        }
        (cap > 0).then(|| peak as f32 / cap as f32)
    }

    /// [parking-market] Where drivers have most been circling: the concerns'
    /// Parking hotspot of the last three days, else where the last driver
    /// gave up looking.
    #[cfg(test)]
    pub(crate) fn parking_trouble_spot(&self) -> Option<Vec2> {
        self.concerns.hotspot(crate::concerns::Concern::Parking, self.clock.day(), 3).map(|(p, _)| p).or(self.economy.parking_shortage_at)
    }

    /// [parking-market] The vacant lot a new parking business would take
    /// for trouble at `at`: none while the lots round it had room at their
    /// busiest (drivers circle for the kerb, not for want of spaces) or one
    /// opened near it these two days; else the nearest vacant lot within
    /// 220 m, not a park or civic site nor right beside another parking
    /// business (a garage may, where it presses hard), that one can be
    /// built on (`parking_plan`, `pressing` as there). [r40-parking] The
    /// nearest lot only when it can take one: a plot too small for a lot
    /// (or one an owner bought) was picked every round, failed, and nothing
    /// opened near that trouble again.
    pub fn parking_site_near(&self, at: Vec2, vacant: &[LotId], pressing: bool) -> Option<LotId> {
        if self.parking_fill_near(at, 220.0).is_some_and(|f| f < PARKING_FULL) {
            return None;
        }
        let tick = self.clock.tick;
        // Every parking business, and whether it opened these two days.
        let lots: Vec<(Vec2, bool)> = self.buildings.iter().filter(|(id, b)| b.is_parking() && !self.vehicles.market.is_private(*id)).filter_map(|(_, b)| self.lots.get(b.lot).map(|l| (l.center, tick.saturating_sub(b.built_tick) < 2 * 1440))).collect();
        if lots.iter().any(|(p, fresh)| *fresh && p.distance(at) < PARKING_SPACING) {
            return None;
        }
        // Never near one just opened, nor right beside another lot
        // ([r40-parking] unless it presses hard here and this is a garage:
        // on big82's east side the one plot on a street stood 42 m from a
        // full lot of 5 spaces, and the rest was backland).
        let fresh_near = |p: Vec2| lots.iter().any(|(q, fresh)| *fresh && q.distance(p) < PARKING_SPACING);
        let beside = |p: Vec2| lots.iter().any(|(q, _)| q.distance(p) < PARKING_NEIGHBOUR);
        let crowded = |l: LotId, p: Vec2| fresh_near(p) || (beside(p) && !(pressing && self.parking_plan(l, true).is_some_and(|d| *d.start() > 0)));
        let mut near: Vec<(f32, LotId)> = vacant
            .iter()
            .copied()
            .filter(|&l| self.lots.get(l).is_some_and(|lot| lot.building.is_none() && !matches!(lot.land_use, LandUse::Park | LandUse::Civic) && lot.center.distance(at) <= 220.0 && !crowded(l, lot.center)))
            .map(|l| (self.lots[l].center.distance(at), l))
            // [r4-decks] Ground under a raised road suits a car park: it
            // counts as nearer.
            .map(|(d, l)| (if self.deck_cap(l).is_some() { d - UNDER_DECK_PULL } else { d }, l))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|(_, l)| l).find(|&l| self.lot_free_for(l, SiteRule::STREET) && self.parking_plan(l, pressing).is_some())
    }

    /// [parking-market] Where drivers circle and the parking there is full,
    /// someone opens more: a resident with the savings to build it (a
    /// surface lot or a car park, by `parking_plan`), on the vacant lot
    /// nearest the trouble. The trigger is drivers circling today
    /// ([`PARKING_CIRCLING`], fewer while the town's parking businesses pay
    /// well, more while they lose money), or streets where drivers keep
    /// failing to park. [r40-parking] Where: every street pressed by misses
    /// (`ParkingMarket::hot_cells`, today's counted as they come), worst
    /// first, then where the concerns heard about parking most these three
    /// days, then where the last driver gave up. Nothing opens while the
    /// lots near the spot had room at their busiest, or within
    /// [`PARKING_SPACING`] of a lot opened these two days. (It stopped once
    /// the town's paid spaces matched its cars, and tried only the six
    /// worst streets after the concerns' one, so one short area far from
    /// the rest never got a lot: big82's east side, day 82.)
    /// True if one opened.
    pub(super) fn maybe_open_parking(&mut self, vacant: &[LotId]) -> bool {
        let circling = self.economy.parking_street_today;
        // The trade's own books: a well-paid trade draws newcomers sooner.
        let need = match self.economy.cover_of(BusinessKind::Parking) {
            Some(c) if c >= 1.3 => PARKING_CIRCLING - 1,
            Some(c) if c < 0.9 => PARKING_CIRCLING * 2 + 2,
            _ => PARKING_CIRCLING,
        };
        // [r18-parking] Or where drivers kept failing to park near where
        // they went these days (`ParkingMarket::demand`).
        let hot = self.vehicles.market.hot_cells(PARKING_DEMAND_CELL);
        if circling < need && hot.is_empty() {
            return false;
        }
        // A few rounds a day look, not every one.
        if (self.clock.tick / self.config.development_interval.max(1)) % 3 != 0 {
            return false;
        }
        let hotspot = self.concerns.hotspot(crate::concerns::Concern::Parking, self.clock.day(), 3).map(|(p, _)| p);
        let spots: Vec<Vec2> = hot.iter().map(|(k, _)| crate::parking_market::cell_center(*k)).chain(hotspot).chain(self.economy.parking_shortage_at).collect();
        // [r40-parking] Drivers circle hard there: a garage even on a small
        // or cheap plot (`parking_plan`).
        let pressing = |w: &Self, at: Vec2| w.vehicles.market.pressure(crate::parking_market::cell_of(at)) >= PARKING_DEMAND_CELL * PRESSING_TIMES;
        // The first spot with a plot to build on, or ([r40-parking] where
        // it presses hard and the free ground is all backland or parks, as
        // round big82's (375,675)) a full surface lot to raise into a garage.
        let pick = spots.iter().find_map(|&at| {
            let p = pressing(self, at);
            match self.parking_site_near(at, vacant, p) {
                Some(l) => Some(Ok((l, p))),
                None if p => self.parking_to_raise_near(at).map(Err),
                None => None,
            }
        });
        let (lot_id, pressed) = match pick {
            Some(Ok(site)) => site,
            Some(Err(lot)) => return self.raise_parking(lot, circling),
            None => return false,
        };
        let lot_pos = self.lots[lot_id].center;
        let car_park = self.parking_plan(lot_id, pressed).is_some_and(|d| *d.start() > 0);
        let cost = if car_park { PARKING_CAR_PARK_COST } else { PARKING_LOT_COST };
        // The founder: a grown-up who can pay for it, the nearer the better.
        let founder = self
            .citizens
            .iter()
            .filter(|(id, c)| c.stage() == crate::citizens::LifeStage::Adult && !self.estate.is_elite(*id) && self.spendable(c) >= cost)
            .filter_map(|(id, c)| c.home.and_then(|h| self.building_lot(h)).map(|l| (id, l.center.distance(lot_pos), self.spendable(c))))
            .filter(|(_, d, _)| *d <= 1500.0)
            .max_by(|a, b| (a.2 - a.1 * 0.5).total_cmp(&(b.2 - b.1 * 0.5)).then(b.0.cmp(&a.0)))
            .map(|(id, _, _)| id);
        // Without a local who can pay, an operator from out of town comes
        // only for real trouble.
        let worst = hot.first().map_or(0.0, |h| h.1);
        if founder.is_none() && circling < need * 3 && worst < PARKING_DEMAND_CELL * 3.0 {
            return false;
        }
        let Some(bid) = self.build_parking_for(lot_id, pressed) else { return false };
        self.economy.parking_street_today = circling.saturating_sub(8);
        let name = self.buildings[bid].name.clone();
        let tick = self.clock.tick;
        match founder {
            Some(f) => {
                let stake = cost.max(self.spendable(&self.citizens[f]) * 0.25).min(cost * 2.0);
                // [ledger] The founder's savings into the business.
                if self.business_account(bid).is_some() {
                    self.transfer(self.purse_of(f), Account::Business(bid), stake, Kind::Investment);
                }
                if let Some(z) = self.buildings[bid].business_mut() {
                    z.origin = Some(format!("Opened by a local with savings where drivers were circling for a space ({circling} today)."));
                }
                self.set_business_owner(bid, f);
                let who = self.citizens[f].name.clone();
                self.citizens[f].remember(tick, format!("Put my savings into {name}. Everyone round here circles for a space."));
                self.social.push_news(tick, format!("🅿 {who} opened {name} where drivers were circling for a space."), lot_pos, None);
            }
            None => {
                if let Some(z) = self.buildings[bid].business_mut() {
                    z.origin = Some(format!("Opened by an operator from out of town: {circling} drivers circled for a space today."));
                }
            }
        }
        self.economy.parking_opened_total += 1;
        // [r18-parking] The demand it was opened for is met for now.
        self.vehicles.market.met_near(lot_pos);
        if self.buildings[bid].floors > 0 {
            self.vehicles.market.stats.garages_opened_total += 1;
        } else {
            self.vehicles.market.stats.lots_opened_total += 1;
        }
        true
    }
}

/// [parking-market] A lot at least this full at its busiest is full: its
/// fee rises, and drivers circling near it may draw a new one.
pub const PARKING_FULL: f32 = 0.85;
/// [r18-parking] How much dearer than its land alone parking gets on the
/// dearest ground (`parking_base_price`): 1 + this at the top.
pub const PARKING_DOWNTOWN: f32 = 4.0;
/// [r18-parking] A building lets spaces only with at least this many.
pub const LET_MIN_SPACES: u16 = 8;
/// [r18-parking] Misses a day (smoothed) in a demand cell that call for a
/// lot near it.
pub const PARKING_DEMAND_CELL: f32 = 3.0;
/// Under this full at its busiest, a lot cuts its fee.
pub const PARKING_SLACK: f32 = 0.4;
/// Drivers circling in a day before someone opens a lot.
pub const PARKING_CIRCLING: u32 = 4;
/// [r40-parking] A parking business has at least this many spaces.
pub const PARKING_MIN_SPACES: u16 = 4;
/// [r40-parking] A street pressed this many times [`PARKING_DEMAND_CELL`]
/// (misses a day) presses hard: a garage even on a small or cheap plot.
pub const PRESSING_TIMES: f32 = 3.0;
/// [r40-parking] Where it presses hard, a plot of at least this many m²
/// gets a garage (`parking_plan`).
pub const PRESSING_GARAGE_AREA: f32 = 150.0;
/// No new lot this near any other parking business, m.
pub const PARKING_NEIGHBOUR: f32 = 70.0;
/// [r4-decks] How much nearer a vacant lot under a raised road counts in
/// the choice of a car park's site (`parking_site_near`), metres.
pub const UNDER_DECK_PULL: f32 = 80.0;
/// No new lot this near one opened in the last two days, m.
pub const PARKING_SPACING: f32 = 150.0;
/// What a founder must have to open a surface lot or a car park.
pub const PARKING_LOT_COST: f32 = 300.0;
pub const PARKING_CAR_PARK_COST: f32 = 1200.0;

/// [r1-roads] (K42) How far a plot's corner may lie off its neighbour's edge
/// and still be joined along it, m: plots cut from different parcels of a
/// curved or skewed block meet along edges that are not quite the same
/// line, and the union left a sliver between them (two pieces), so the
/// third of three car parks side by side never joined the other two.
pub const PLOT_JOIN_SLACK: f32 = 1.0;

/// [r1-roads] (K42) The outline of two neighbouring plots joined: the
/// corners of each lying within `PLOT_JOIN_SLACK` of the other's outline are
/// put on it first, so the two meet along one line. None when they do not
/// make one piece.
pub fn join_plots(a: &[Vec2], b: &[Vec2]) -> Option<Vec<Vec2>> {
    let snap = |pts: &[Vec2], onto: &[Vec2]| -> Vec<Vec2> {
        pts.iter()
            .map(|&p| {
                let n = onto.len();
                let mut best = (f32::INFINITY, p);
                for i in 0..n {
                    let (_, q) = crate::geom::project_on_segment(p, onto[i], onto[(i + 1) % n]);
                    let d = q.distance(p);
                    if d < best.0 {
                        best = (d, q);
                    }
                }
                if best.0 <= PLOT_JOIN_SLACK { best.1 } else { p }
            })
            .collect()
    };
    let b2 = snap(b, a);
    let pieces = crate::zoning::union_outlines(&[a.to_vec(), b2.clone()]);
    if pieces.len() != 1 {
        return None;
    }
    crate::zoning::joined_outline(&[a.to_vec(), b2])
}
