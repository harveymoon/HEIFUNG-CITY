//! [tenants] Several businesses in one building. A building that can be let
//! in parts is cut into units when it opens (`World::plan_units`): shopfronts
//! along its street front on the ground floor (under flats, under offices, a
//! two-storey mall base under a supertall) and, in an office or shop
//! building, ranges of upper floors. Its own business (`Building::business`)
//! has the units its kind and staff want; the rest are let, each to a
//! business of its own: a tenant, a record in `World::buildings` with
//! `unit_of` set to the host, so it hires, sells, orders, keeps books and an
//! account like any business, but stands on the host's lot, is drawn as the
//! host and goes when the host goes.
//!
//! Nobody assigns the space: owners let empty units to whatever the market
//! would open (`World::let_units`, the same reading as a new building's
//! business), a business doing well takes the empty unit next door
//! (`World::grow_into_units`), one that shuts frees its units, and a
//! business that loses its building moves into an empty unit nearby before
//! it builds anew (`relocate.rs`). Tenants pay their owner rent by floor
//! area (`World::shop_rent`).
//!
//! No draws from the world's stream: every pick is a hash of the building's
//! seed and the day.

use super::*;
use crate::buildings::{Occupant, Unit, UnitRole};
use crate::estate::OwnerKind;
use crate::hash::hash01;

/// Street front a shopfront takes, m.
pub const SHOPFRONT_WIDTH: f32 = 14.0;
/// Shopfronts along one street front at most.
pub const MAX_SHOPFRONTS: usize = 4;
/// Shops in a supertall's mall base: four, two more for each extra plot of
/// its podium, at most this many.
pub const MAX_MALL_SHOPS: usize = 10;
/// [r42-density] Shops on the ground floor of a podium tower at most, and
/// the big floors over them (a gym, a food hall, a supermarket).
pub const MAX_PODIUM_SHOPS: usize = 8;
pub const PODIUM_BIG_SHOPS: usize = 2;
/// [r42-density] How far people walk for bread, m (straight line: about
/// four minutes on foot), and how many must live within it for a block of
/// apartments there to open a shop of its own when none is.
pub const SHOP_REACH: f32 = 300.0;
pub const SHOP_REACH_PEOPLE: usize = 120;
/// [r42-density] People living within this of a shopfront, m, are its
/// street, and this many of them keep a shop (Hong Kong's old districts
/// have one for every 80 to 100): with more, another opens under the homes.
pub const STREET_REACH: f32 = 150.0;
pub const PEOPLE_A_SHOP: usize = 90;
/// [r42-density] Shops let that way in a day, at most, over the owners' own
/// allowance.
pub const STREET_LETS_PER_DAY: usize = 8;
/// A shop as its building's own business keeps upper floors only up to
/// this many jobs; the floors above are let as offices.
pub const RETAIL_MAX_JOBS: u16 = 24;
/// Floor area of a home, m²: a unit's rent per m² is a home's rent here
/// over this, times [`UNIT_RENT_SHARE`].
pub const HOME_M2: f32 = 70.0;
/// A business unit's rent per m² against a home's in the same building.
pub const UNIT_RENT_SHARE: f32 = 0.12;
/// Chance a day that the owner lets an empty unit, at full demand.
pub const LET_CHANCE: f32 = 0.3;
/// [r37-econ] (audit item 41) The kinds of host that let units, each on
/// its own allowance a day across the city and its own units a building a
/// day: the one table (it was four constants, two named `LETS_PER_DAY`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetClass {
    /// A building on the street: one unit a building, 8 a day.
    Street,
    /// [malls] A mall: up to two units a building, 2 a day, more readily
    /// (shoppers come for the mall).
    Mall,
    /// [megablocks] An arcology: its residents are its custom, its offices
    /// let whether or not the town is short of jobs; two a building, 5 a day.
    Mega,
    /// [r25-viewdeck] A ferry terminal: the operator lets its cafe and
    /// kiosk (`FERRY_LET_CHANCE`); one a building, 4 a day.
    Ferry,
}

impl LetClass {
    pub const ALL: [LetClass; 4] = [LetClass::Street, LetClass::Mall, LetClass::Mega, LetClass::Ferry];

    pub fn of(b: &Building) -> LetClass {
        if b.port.is_some_and(|k| k.is_ferry()) {
            LetClass::Ferry
        } else if b.plot.form == Some(crate::estate::Form::MegaBlock) {
            LetClass::Mega
        } else if b.plot.form.is_some_and(|f| f.is_mall()) {
            LetClass::Mall
        } else {
            LetClass::Street
        }
    }

    /// Units let across the city in a day, at most.
    pub fn allowance(self) -> usize {
        match self {
            LetClass::Street => 8,
            LetClass::Mall => 2,
            LetClass::Mega => 5,
            LetClass::Ferry => 4,
        }
    }

    /// Units one building lets in a day, at most.
    pub fn units_a_day(self) -> usize {
        match self {
            LetClass::Street | LetClass::Ferry => 1,
            LetClass::Mall | LetClass::Mega => 2,
        }
    }
}
/// Units taken by growing businesses in a day, at most.
pub const GROWS_PER_DAY: usize = 4;
/// Days a shut tenant's sign stays up before its unit is to let again.
pub const SHUT_DAYS: u8 = 3;

/// [r25-viewdeck] A ferry terminal's let units: a cafe (48 m², three
/// staff) and a kiosk (16 m², two): the size of a station cafe and a
/// newsagent's booth.
pub const FERRY_UNITS: [(f32, u16); 2] = [(48.0, 3), (16.0, 2)];
/// [r25-viewdeck] The chance a day that a ferry terminal lets an empty
/// unit (one a day each, if the market would open a trade there): the
/// operator lets its concessions, the passengers are their custom, so it
/// does not wait on the town's demand for shops. (Was twice a street's
/// chance inside the town's 8 lets a day: 1 of 12 units let in 4 days on
/// the island city, and no rider ever bought anything.)
pub const FERRY_LET_CHANCE: f32 = 0.5;
/// [r25-viewdeck] Share of riders coming to wait for a ferry who buy
/// something at the terminal's cafe or kiosk (if one is let and open).
pub const FERRY_BUY_SHARE: f32 = 0.3;

/// Kinds that fit a shopfront: shops customers walk into.
pub fn fits_shopfront(kind: BusinessKind) -> bool {
    // [r16-tidy] A column of the catalogue now.
    crate::catalogue::business(kind).shopfront
}

/// The units a building would be let in, all empty, from its floors, its
/// street front (`frontage`, m; 0 for backland) and the floor area of one
/// storey (`plate`, m²). Empty for what is one business or none: houses and
/// walk-ups, sheds, yards and forecourts, the city's structures, sites.
pub fn unit_layout(b: &Building, frontage: f32, plate: f32) -> Vec<Unit> {
    // [r25-viewdeck] (PT30-4, Harvey: "usually they have some commercial
    // space in the ground floor") A ferry terminal lets a cafe and a kiosk
    // on its ground floor beside its own ticket office: real businesses
    // that sell to the passengers waiting for the boat.
    if b.port.is_some_and(|k| k.is_ferry()) && b.operating() && !b.is_tenant() {
        return FERRY_UNITS.iter().map(|&(area, jobs)| Unit { lo: 0, hi: 0, share: 0.0, area, shopfront: true, jobs, occupant: Occupant::Vacant, vacant_since: 0, role: UnitRole::Shop, sign: None, post_m2: 0.0 }).collect();
    }
    if !b.operating() || b.is_special() || b.is_parking() || b.plot.form.is_some_and(|f| f.owner_occupied()) {
        return Vec::new();
    }
    // [malls] A strip mall, mall or mega-mall has its own layout, whatever
    // its own store is.
    if let Some(form) = b.plot.form.filter(|f| f.is_mall()) {
        return super::malls::mall_layout(form, b.floors.max(1), frontage, plate);
    }
    // [megablocks] An arcology's street halls, market hall and offices.
    if let Some(m) = b.plot.megablock.filter(|_| b.plot.form == Some(crate::estate::Form::MegaBlock)) {
        return crate::megablock::layout(&m, plate);
    }
    if b.business().is_some_and(|z| z.kind.max_floors().is_some() || z.kind.needs_site() || z.kind.industry().is_some()) {
        return Vec::new();
    }
    let tower = b.plot.tower.is_some();
    let floors = b.floors.max(1);
    // [r46-estates] An estate's block lets the row of shops at its foot,
    // where it has one.
    if b.plot.form == Some(crate::estate::Form::EstateBlock) {
        let shops = b.plot.housing.map_or(0, |p| p.shops);
        return (0..shops).map(|_| Unit { lo: 0, hi: 0, share: 0.0, area: crate::housing::SHOP_M2, shopfront: true, jobs: 0, occupant: Occupant::Vacant, vacant_since: 0, role: UnitRole::Shop, sign: None, post_m2: 0.0 }).collect();
    }
    if b.plot.form == Some(crate::estate::Form::PodiumTower) {
        return podium_layout(b.land_use, floors, frontage, plate);
    }
    let ok = match b.land_use {
        LandUse::Residential => tower || (floors >= 3 && frontage > 0.0),
        LandUse::Commercial => tower || floors >= 2,
        _ => false,
    };
    if !ok {
        return Vec::new();
    }
    // A supertall's mall base is its two lowest storeys.
    let (shops, base_top) = if tower {
        ((4 + 2 * b.plot.extra_lots.len()).min(MAX_MALL_SHOPS), 1u8.min(floors - 1))
    } else {
        (((frontage / SHOPFRONT_WIDTH).floor() as usize).clamp(1, MAX_SHOPFRONTS), 0)
    };
    let mut v = Vec::new();
    let share = 1.0 / shops as f32;
    for _ in 0..shops {
        v.push(Unit { lo: 0, hi: base_top, share, area: plate * share * (base_top + 1) as f32, shopfront: true, jobs: 0, occupant: Occupant::Vacant, vacant_since: 0, role: UnitRole::Shop, sign: None, post_m2: 0.0 });
    }
    if b.land_use == LandUse::Commercial {
        // Upper floors in ranges: a floor each in a low block, up to eight
        // ranges of three or more in a tower.
        let first = base_top + 1;
        let upper = floors.saturating_sub(first);
        if upper > 0 {
            let band = if upper <= 3 { 1 } else { upper.div_ceil(8).max(3) };
            let mut lo = first;
            while lo < floors {
                let hi = (lo + band - 1).min(floors - 1);
                v.push(Unit { lo, hi, share: 1.0, area: plate * (hi - lo + 1) as f32, shopfront: false, jobs: 0, occupant: Occupant::Vacant, vacant_since: 0, role: UnitRole::Shop, sign: None, post_m2: 0.0 });
                lo = hi + 1;
            }
        }
    }
    v
}

/// [r42-density] The units of a podium tower whose podium floor is `plate`
/// m2: a row of shops along the street, big shops over them, and offices
/// in the rest of the podium and up the tower where it is an office tower
/// (under apartments the rest of the podium is the lobby, the garage and the
/// residents' own).
fn podium_layout(lu: LandUse, floors: u8, frontage: f32, plate: f32) -> Vec<Unit> {
    let unit = |lo: u8, hi: u8, share: f32, area: f32, shopfront: bool| Unit { lo, hi, share, area, shopfront, jobs: 0, occupant: Occupant::Vacant, vacant_since: 0, role: UnitRole::Shop, sign: None, post_m2: 0.0 };
    let pod = crate::podium::podium_floors(floors);
    let shaft = plate * crate::podium::TOWER_COVER / crate::podium::PODIUM_COVER;
    let shops = ((frontage / SHOPFRONT_WIDTH * 1.5).round() as usize).clamp(3, MAX_PODIUM_SHOPS);
    // A tenth of the ground floor is the lobbies'.
    let share = 0.9 / shops as f32;
    let mut v: Vec<Unit> = (0..shops).map(|_| unit(0, 0, share, plate * share, true)).collect();
    let big = 1.0 / PODIUM_BIG_SHOPS as f32;
    v.extend((0..PODIUM_BIG_SHOPS).map(|_| unit(1, 1, big, plate * big, true)));
    if lu == LandUse::Commercial {
        if pod > 2 {
            v.push(unit(2, pod - 1, 1.0, plate * (pod - 2) as f32, false));
        }
        let band = floors.saturating_sub(pod).div_ceil(8).max(3);
        let mut lo = pod;
        while lo < floors {
            let hi = (lo + band - 1).min(floors - 1);
            v.push(unit(lo, hi, 1.0, shaft * (hi - lo + 1) as f32, false));
            lo = hi + 1;
        }
    }
    v
}

/// Give the building's own business its units: a shop the shopfronts and
/// the floors over them up to [`RETAIL_MAX_JOBS`], anything else the upper
/// floors (and the shopfronts too when `keep_shops`: an owner that keeps
/// its street front). With `staff`, at least units enough for that many
/// staff, so no one is laid off by the cut (a save from before units).
/// The unit jobs must be set (`recompute_capacity`).
pub fn assign_main(b: &mut Building, keep_shops: bool, staff: u16) {
    let Some(kind) = b.business().map(|z| z.kind) else { return };
    // [malls] A mall's own store has one unit (an anchor if there is one);
    // the rest are let.
    if b.plot.form.is_some_and(|f| f.is_mall()) {
        super::malls::assign_mall_main(b, kind, staff);
        return;
    }
    let shop = fits_shopfront(kind);
    let mut own = 0u16;
    for u in b.units.iter_mut() {
        let take = if u.shopfront { shop || keep_shops } else { !shop || own < RETAIL_MAX_JOBS };
        if take {
            u.occupant = Occupant::Main;
            own += u.jobs;
        }
    }
    // Shops first for a shop, floors first for the rest.
    let mut order: Vec<usize> = (0..b.units.len()).collect();
    order.sort_by_key(|&i| (b.units[i].shopfront != shop, i));
    for i in order {
        if own >= staff {
            break;
        }
        let u = &mut b.units[i];
        if u.vacant() {
            u.occupant = Occupant::Main;
            own += u.jobs;
        }
    }
}

impl World {
    /// [tenants] The building `bid` stands in: its host for a tenant, else
    /// itself.
    pub fn host_of(&self, bid: BuildingId) -> BuildingId {
        self.buildings.get(bid).and_then(|b| b.unit_of).unwrap_or(bid)
    }

    /// [r25-viewdeck] A rider come to wait for a ferry at `terminal` buys
    /// a coffee and a bite at its cafe, or something at its kiosk, now
    /// and then ([`FERRY_BUY_SHARE`], by a hash of who and when): only
    /// from a tenant that is open with stock, and only what they can pay
    /// for (`World::buy`: the sale, the stock and the satiety as any shop's).
    pub(in crate::world) fn ferry_concession(&mut self, id: CitizenId, terminal: BuildingId) {
        use crate::market::Resource;
        let Some(c) = self.citizens.get(id) else { return };
        if hash01(c.seed, self.clock.tick, 0xFE77) >= FERRY_BUY_SHARE {
            return;
        }
        let hour = self.clock.hour() as u8;
        let mut pick = None;
        for t in self.tenants_of(terminal) {
            let Some(b) = self.buildings.get(t).filter(|b| b.serves_at(hour)) else { continue };
            let Some(z) = b.business().filter(|z| !z.closed) else { continue };
            let r = [Resource::BakedGoods, Resource::Groceries].into_iter().find(|r| z.sells(*r) && z.stock_of(*r) >= 1.0);
            if let Some(r) = r {
                pick = Some((t, r));
                break;
            }
        }
        let Some((shop, r)) = pick else { return };
        if self.can_afford(id, shop, r) {
            self.buy(id, shop, r);
        }
    }

    /// [tenants] The businesses renting units in `bid`, in unit order.
    pub fn tenants_of(&self, bid: BuildingId) -> Vec<BuildingId> {
        let mut v: Vec<BuildingId> = Vec::new();
        if let Some(b) = self.buildings.get(bid) {
            for u in &b.units {
                if let Occupant::Tenant(t) = u.occupant {
                    if !v.contains(&t) && self.buildings.contains_key(t) {
                        v.push(t);
                    }
                }
            }
        }
        v
    }

    /// [tenants] Floor area `bid`'s business has: its units, or for a
    /// building that is one business, all of it.
    pub fn business_area(&self, bid: BuildingId) -> f32 {
        let Some(b) = self.buildings.get(bid) else { return 0.0 };
        match b.unit_of {
            Some(h) => self.buildings.get(h).map_or(0.0, |h| h.units.iter().filter(|u| u.occupant == Occupant::Tenant(bid)).map(|u| u.area).sum()),
            None if !b.units.is_empty() => b.units.iter().filter(|u| u.occupant == Occupant::Main).map(|u| u.area).sum(),
            None => b.floor_area(),
        }
    }

    /// [tenants] Cut `bid` into units if it can be let in parts and is not
    /// yet (`unit_layout`). `migrate`: a building from a save before units,
    /// whose business keeps units for all its staff.
    pub(super) fn plan_units(&mut self, bid: BuildingId, migrate: bool) {
        self.measure_ground(bid);
        let Some(b) = self.buildings.get(bid) else { return };
        if !b.units.is_empty() || b.is_tenant() {
            return;
        }
        let Some(lot) = self.footprint(bid) else { return };
        let frontage = if lot.landlocked { 0.0 } else { lot.front_edge[0].distance(lot.front_edge[1]) };
        let plate = b.storey_m2(0);
        let mut units = unit_layout(b, frontage, plate);
        if units.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        for u in units.iter_mut() {
            u.vacant_since = tick;
        }
        // A mega-corp or firm running its own building keeps its street
        // front, or lets it: its own call, by the building's seed.
        let keep_shops = match b.plot.owner.and_then(|o| self.estate.owners.get(o)).map(|o| &o.kind) {
            Some(OwnerKind::MegaCorp { .. } | OwnerKind::Firm { .. }) => hash01(b.seed, 0x5409, 0) < 0.5,
            _ => false,
        };
        let staff = if migrate { b.workers.len() as u16 } else { 0 };
        let b = &mut self.buildings[bid];
        // [r42-density] A save from before units is from before posts went
        // by floor area too: its floors keep the posts they had.
        if migrate && b.jobs > 0 {
            let m2 = units.iter().map(|u| u.area).sum::<f32>() / b.jobs as f32 * 0.98;
            for u in units.iter_mut() {
                u.post_m2 = m2;
            }
        }
        b.units = units;
        b.recompute_capacity();
        assign_main(b, keep_shops, staff);
        for u in b.units.iter_mut().filter(|u| u.vacant()) {
            u.post_m2 = 0.0;
        }
        b.recompute_capacity();
        // Staff beyond the business's units (none on a migration).
        self.trim_staff(bid, "let part of its floors");
        self.events.push(SimEvent::BuildingChanged(bid));
    }

    /// [r39-hunt] (BH-4) The one way a place whose posts were cut (floors
    /// let, its own business gone, a smaller trade moved in) lets go of the
    /// staff it has no posts for, the last hired first.
    pub(super) fn trim_staff(&mut self, bid: BuildingId, why: &str) {
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let posts = b.jobs as usize;
        if b.workers.len() <= posts {
            return;
        }
        let gone = b.workers.split_off(posts);
        let name = b.name.clone();
        for c in gone {
            if self.citizens.get(c).is_some_and(|x| x.work == Some(bid)) {
                self.lay_off(c, Some(format!("{name} {why}. Out of a job.")));
            }
        }
    }

    /// [tenants] A business opens in unit `i` of `host`: a tenant record on
    /// the host's lot, its till opened at the business's float. Returns it.
    pub(super) fn open_tenant(&mut self, host: BuildingId, i: usize, z: Business, name: Option<String>) -> Option<BuildingId> {
        let h = self.buildings.get(host)?;
        let u = *h.units.get(i)?;
        if !u.vacant() || !h.operating() {
            return None;
        }
        let kind = z.kind;
        let seed = crate::hash::mix2(h.seed, 0x7E4A_0000 ^ (i as u64) ^ (self.clock.day() << 8));
        let name = name.or_else(|| names::business_name(kind, seed)).unwrap_or_else(|| format!("{} unit {}", h.name, i + 1));
        let mut t = Building::new(h.lot, LandUse::Commercial, u.floors(), h.tier, seed, name, self.clock.tick, h.land_value);
        t.unit_of = Some(host);
        t.condition = h.condition;
        t.look = h.look;
        t.homes = 0;
        t.jobs = u.jobs;
        t.parking_capacity = 0;
        t.rent = h.rent;
        let tid = self.buildings.insert(t);
        self.buildings[host].units[i].occupant = Occupant::Tenant(tid);
        self.set_business(tid, Some(z));
        self.events.push(SimEvent::BuildingChanged(host));
        Some(tid)
    }

    /// [tenants] Tenant `tid` leaves: its staff are let go (with `memory`),
    /// anyone inside steps out, its units are to let, its record and
    /// account close (what is left in the till leaves town).
    pub(super) fn vacate_tenant(&mut self, tid: BuildingId, memory: Option<String>) {
        let Some(t) = self.buildings.get(tid) else { return };
        let Some(host) = t.unit_of else { return };
        let tick = self.clock.tick;
        let workers = t.workers.clone();
        let out = self.lots.get(t.lot).map(|l| l.entrance());
        for c in workers {
            if self.citizens.get(c).is_some_and(|x| x.work == Some(tid)) {
                self.lay_off(c, memory.clone());
            }
        }
        for c in self.citizens.values_mut().filter(|c| c.inside == Some(tid)) {
            c.inside = None;
            c.activity = Activity::Idle;
            c.next_decision_tick = tick + 1;
            if let Some(p) = out {
                c.pos = p;
                c.prev_pos = p;
            }
        }
        if let Some(h) = self.buildings.get_mut(host) {
            for u in h.units.iter_mut().filter(|u| u.occupant == Occupant::Tenant(tid)) {
                (u.occupant, u.post_m2) = (Occupant::Vacant, 0.0);
                u.vacant_since = tick;
            }
        }
        let lot = self.buildings[tid].lot;
        self.set_business(tid, None);
        self.remove_building(tid, lot);
        self.events.push(SimEvent::BuildingChanged(host));
    }

    /// [tenants] `host` is coming down or being rebuilt: each tenant packs
    /// up to move (`pack_business_at`, an empty unit or a new building
    /// nearby) or shuts; its staff go now and the units with the building.
    /// The records themselves go at the next `sync_tenants`, so a loop over
    /// the buildings that pulls one down never meets a missing key.
    pub(super) fn evict_tenants(&mut self, host: BuildingId, why: &str) {
        let tenants = self.tenants_of(host);
        let Some(h) = self.buildings.get(host) else { return };
        let name = h.name.clone();
        let from = self.lots.get(h.lot).map_or(Vec2::ZERO, |l| l.center);
        for t in tenants {
            let area = self.business_area(t) / self.buildings[t].floors.max(1) as f32 / crate::posts::BUILT_COVER;
            self.pack_business_at(t, why, from, area, LandUse::Commercial);
            self.retire_tenant(t, Some(format!("{name} is coming down; the shop downstairs had to go.")));
        }
        if let Some(h) = self.buildings.get_mut(host) {
            h.units.clear();
        }
    }

    /// [tenants] Tenant `tid` stops trading: its staff let go (with
    /// `memory`), anyone inside out, its business shut and its units to
    /// let. The record goes at the next `sync_tenants` (`vacate_tenant`).
    pub(super) fn retire_tenant(&mut self, tid: BuildingId, memory: Option<String>) {
        let Some(t) = self.buildings.get_mut(tid) else { return };
        let Some(host) = t.unit_of else { return };
        let workers = std::mem::take(&mut t.workers);
        t.clear_visitors();
        if let Some(z) = t.business_mut() {
            z.closed = true;
        }
        for c in workers {
            if self.citizens.get(c).is_some_and(|x| x.work == Some(tid)) {
                self.lay_off(c, memory.clone());
            }
        }
        let tick = self.clock.tick;
        for c in self.citizens.values_mut().filter(|c| c.inside == Some(tid)) {
            c.inside = None;
            c.activity = Activity::Idle;
            c.next_decision_tick = tick + 1;
        }
        if let Some(h) = self.buildings.get_mut(host) {
            for u in h.units.iter_mut().filter(|u| u.occupant == Occupant::Tenant(tid)) {
                (u.occupant, u.post_m2) = (Occupant::Vacant, 0.0);
                u.vacant_since = tick;
            }
        }
        self.events.push(SimEvent::BuildingChanged(host));
    }

    /// [tenants] Every hour: tenants whose host is gone, or no longer
    /// open (a site, coming down), leave; the rest stand as their host
    /// does (its lot, condition, tier, look, rent) and staff the units they
    /// have.
    pub(super) fn sync_tenants(&mut self) {
        // [r4-leisure-places] The sign over each unit's door: its trade.
        let mut changed: Vec<BuildingId> = Vec::new();
        let kind_of = |b: &Building| b.business().filter(|z| !z.closed).map(|z| z.kind);
        let signs: Vec<(BuildingId, Vec<Option<BusinessKind>>)> = self
            .buildings
            .iter()
            .filter(|(_, b)| !b.units.is_empty())
            .map(|(id, b)| {
                let v = b.units.iter().map(|u| match u.occupant {
                    Occupant::Main => kind_of(b),
                    Occupant::Tenant(t) => self.buildings.get(t).and_then(kind_of),
                    Occupant::Vacant => None,
                });
                (id, v.collect())
            })
            .collect();
        // [r11-lot-memory] A shopfront whose trade changed: remembered.
        let mut was: Vec<(BuildingId, u8, BusinessKind, Option<BusinessKind>)> = Vec::new();
        for (id, v) in signs {
            let b = &mut self.buildings[id];
            let mut any = false;
            for (i, (u, s)) in b.units.iter_mut().zip(v).enumerate() {
                if u.sign != s {
                    if let (Some(old), true) = (u.sign, u.shopfront) {
                        was.push((id, i.min(255) as u8, old, s));
                    }
                    u.sign = s;
                    any |= u.shopfront;
                }
            }
            if any {
                changed.push(id);
            }
        }
        for (id, unit, old, now) in was {
            self.remember_change(id, Some(unit), old, String::new(), now);
        }
        for id in changed {
            self.events.push(SimEvent::BuildingChanged(id));
        }
        let tenants: Vec<(BuildingId, BuildingId)> = self.buildings.iter().filter_map(|(id, b)| b.unit_of.map(|h| (id, h))).collect();
        for (tid, host) in tenants {
            let ok = self.buildings.get(host).is_some_and(|h| h.operating() && h.units.iter().any(|u| u.occupant == Occupant::Tenant(tid)));
            if !ok {
                // Its unit was never freed by `evict_tenants` (a path that
                // removed the host directly): the record goes all the same.
                if let Some(h) = self.buildings.get_mut(host) {
                    h.units.retain(|u| u.occupant != Occupant::Tenant(tid));
                }
                self.vacate_tenant(tid, Some("The building was cleared. Out of a job.".to_string()));
                continue;
            }
            let h = &self.buildings[host];
            let (lot, cond, tier, look, rent, lv) = (h.lot, h.condition, h.tier, h.look, h.rent, h.land_value);
            let jobs: u16 = h.units.iter().filter(|u| u.occupant == Occupant::Tenant(tid)).map(|u| u.jobs).sum();
            let floors = h.units.iter().filter(|u| u.occupant == Occupant::Tenant(tid)).map(|u| u.floors()).sum::<u8>().max(1);
            let t = &mut self.buildings[tid];
            t.lot = lot;
            t.condition = cond;
            t.tier = tier;
            t.look = look;
            t.rent = rent;
            t.land_value = lv;
            t.jobs = jobs;
            t.floors = floors;
        }
    }

    /// [tenants] Once a day, after the businesses' books: shut tenants
    /// leave their units, owners let empty units, growing businesses take
    /// the unit next door.
    pub(super) fn daily_tenants(&mut self) {
        let shut: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.is_tenant() && b.business().is_some_and(|z| z.closed && z.broke_days >= SHUT_DAYS)).map(|(id, _)| id).collect();
        for t in shut {
            self.vacate_tenant(t, None);
        }
        self.sync_tenants();
        self.let_to_the_street();
        self.let_units();
        self.grow_into_units();
    }

    /// [tenants] The kinds of shop an empty shopfront in `host` could be.
    fn shopfront_menu(&self, host: BuildingId, jobs: u16, role: UnitRole) -> &'static [BusinessKind] {
        let Some(h) = self.buildings.get(host) else { return &[] };
        let dear = self.lots.get(h.lot).is_some_and(|l| self.land_value.at(l.center) >= super::campus::DOWNTOWN_VALUE);
        let mall = h.plot.form.is_some_and(|f| f.is_mall());
        // [malls] Anchors are big stores, the food court cafés and bakeries;
        // a mall's shops are the whole menu (it is where the shops are).
        // [r4-leisure-places] Shops under flats are the neighbourhood's
        // corner places to eat; an office block's ground floor its lunch
        // counters; a leisure block's its bars and karaoke; malls get food
        // courts, arcades and gyms.
        use BusinessKind as K;
        let ferry = h.port.is_some_and(|k| k.is_ferry());
        if ferry && jobs >= 3 {
            // [r25-viewdeck] A terminal's cafe; its kiosk.
            &[K::Cafe, K::Bakery, K::BubbleTea]
        } else if ferry {
            &[K::Grocery, K::Bakery, K::BubbleTea]
        } else if role == UnitRole::Anchor {
            &[K::Grocery, K::GadgetShop, K::Gym]
        } else if role == UnitRole::FoodCourt {
            &[K::Cafe, K::Bakery, K::NoodleBar, K::PizzaPlace, K::BubbleTea, K::Diner]
        } else if h.land_use == LandUse::Entertainment {
            &[K::Bar, K::KaraokeBox, K::ComedyClub, K::Arcade, K::NoodleBar]
        } else if h.business().is_some_and(|z| z.kind == K::Office) {
            &[K::Cafe, K::BubbleTea, K::NoodleBar, K::Diner, K::FoodHall]
        } else if mall {
            &[K::Grocery, K::Bakery, K::GadgetShop, K::Cafe, K::Bookshop, K::Arcade, K::Gym, K::BubbleTea]
        } else if h.plot.form == Some(crate::estate::Form::MegaBlock) {
            // [megablocks] An arcology's street halls: a town's worth.
            &[K::Grocery, K::Bakery, K::GadgetShop, K::Cafe, K::Bookshop, K::NoodleBar, K::BubbleTea, K::Bar, K::KaraokeBox, K::Arcade, K::Diner, K::PizzaPlace, K::BikeShop]
        } else if dear {
            &[K::Grocery, K::Bakery, K::GadgetShop, K::Cafe, K::Bookshop, K::NoodleBar, K::BubbleTea]
        } else if h.homes > 0 {
            &[K::Grocery, K::Bakery, K::GadgetShop, K::Diner, K::NoodleBar, K::PizzaPlace, K::BubbleTea]
        } else {
            &[K::Grocery, K::Bakery, K::GadgetShop]
        }
    }

    /// [tenants] What an empty shopfront in `host` would open as: one of
    /// the shop kinds the market would open now (`kinds_viable`), cafés and
    /// bookshops on expensive streets too; picked by hash. `None`: nothing would
    /// pay its way here.
    pub(in crate::world) fn shop_for_unit(&self, host: BuildingId, jobs: u16, salt: u64, role: UnitRole) -> Option<BusinessKind> {
        let h = self.buildings.get(host)?;
        use BusinessKind as K;
        let menu = self.shopfront_menu(host, jobs, role);
        let mut viable = self.kinds_viable_as(menu, Some(jobs), true);
        // [r12-hunger] Where people are hungry, the kinds on the menu that
        // feed them.
        if self.lots.get(h.lot).is_some_and(|l| self.food_need.pull(l.center) >= super::food_need::FOOD_PULL) {
            let food: Vec<BusinessKind> = viable.iter().copied().filter(|k| super::food_need::FOOD_KINDS.contains(k) || *k == K::Bakery).collect();
            if !food.is_empty() {
                viable = food;
            }
        }
        // A block of offices or a leisure block in a hamlet (no lunch counter
        // or bar would pay yet) lets its shopfronts as any street does.
        if viable.is_empty() && (h.land_use == LandUse::Entertainment || h.business().is_some_and(|z| z.kind == K::Office)) {
            viable = self.kinds_viable(&[K::Grocery, K::Bakery, K::GadgetShop], Some(jobs));
        }
        if viable.is_empty() {
            return None;
        }
        let k = (hash01(h.seed, salt, 0x5409) * viable.len() as f32) as usize;
        viable.get(k.min(viable.len() - 1)).copied()
    }

    /// [tenants] Owners let empty units: a shopfront to a shop the market
    /// would open, more readily the more the city wants shops; upper floors
    /// to offices while the city is short of jobs. Each kind of host
    /// ([`LetClass`]: a street building, a mall, a mega-block, a ferry
    /// terminal) lets up to its units a building and its allowance in all
    /// a day. [r37-econ] (audit item 41) One loop for every kind, the
    /// allowance checked before each unit (a mega-block let 6 of its 5, a
    /// mall 3 of its 2, when two units went at once).
    pub(super) fn let_units(&mut self) {
        let day = self.clock.day();
        let demand = self.economy.demand_for(LandUse::Commercial).clamp(0.0, 1.0);
        let short_of_jobs = self.economy.job_gap();
        let hosts = self.hosts_to_let();
        let mut today = [0usize; LetClass::ALL.len()];
        for host in hosts {
            if LetClass::ALL.iter().all(|c| today[*c as usize] >= c.allowance()) {
                break;
            }
            let class = LetClass::of(&self.buildings[host]);
            let vacant: Vec<usize> = self.buildings[host].units.iter().enumerate().filter(|(_, u)| u.vacant()).map(|(i, _)| i).take(class.units_a_day()).collect();
            for i in vacant {
                if today[class as usize] >= class.allowance() {
                    break;
                }
                let h = &self.buildings[host];
                let (seed, u) = (h.seed, h.units[i]);
                let chance = match class {
                    LetClass::Ferry => FERRY_LET_CHANCE,
                    // Its own residents are custom enough for its halls;
                    // offices come as the town grows.
                    LetClass::Mega if u.shopfront => LET_CHANCE * (0.5 + demand + h.residents.len() as f32 / 1500.0).min(1.6),
                    LetClass::Mega => LET_CHANCE * (0.8 + (short_of_jobs * 10.0).clamp(0.0, 1.0)),
                    // [r12-hunger] Hunger round it is demand for its shopfront too.
                    _ if u.shopfront => {
                        let hunger = self.lots.get(h.lot).map_or(0.0, |l| self.food_need.pull(l.center));
                        let pull = if class == LetClass::Mall { super::malls::MALL_LET_PULL } else { 1.0 };
                        LET_CHANCE * (0.25 + demand.max(hunger)) * pull
                    }
                    _ => LET_CHANCE * (short_of_jobs * 10.0).clamp(0.0, 1.0),
                };
                let salt = if class == LetClass::Mega { 0x3E6A ^ i as u64 } else { i as u64 };
                if hash01(seed, day, salt) >= chance {
                    continue;
                }
                let pick = if matches!(class, LetClass::Mall | LetClass::Mega) { day ^ ((i as u64) << 20) } else { day };
                let kind = if u.shopfront { self.shop_for_unit(host, u.jobs, pick, u.role) } else { Some(BusinessKind::Office) };
                let Some(kind) = kind else { continue };
                let mut z = Business::new(kind, u.jobs);
                let what = match (class, u.role) {
                    (LetClass::Mega, UnitRole::FoodCourt) => "a market-hall counter",
                    (LetClass::Mega, _) if u.shopfront => "a unit in the street halls",
                    (LetClass::Mega, _) => "an office suite",
                    (_, UnitRole::Anchor) => "the anchor store",
                    (_, UnitRole::FoodCourt) => "a food-court counter",
                    (_, UnitRole::Shop) if u.shopfront => "a shopfront",
                    (_, UnitRole::Shop) => "offices",
                };
                z.origin = Some(format!("Took {what} of {}, empty {} days.", self.buildings[host].name, self.clock.tick.saturating_sub(u.vacant_since) / 1440));
                if self.open_tenant(host, i, z, None).is_some() {
                    today[class as usize] += 1;
                    self.economy.market.tenants_let_total += 1;
                }
            }
        }
    }

    /// [tenants] Open buildings with a unit to let.
    fn hosts_to_let(&self) -> Vec<BuildingId> {
        self.buildings.iter().filter(|(_, b)| b.vacant_units() > 0 && b.operating() && !b.is_derelict()).map(|(id, _)| id).collect()
    }

    /// [r42-density] Shops under homes follow the people who live around them:
    /// a block of apartments with an empty shopfront lets it where more than
    /// [`PEOPLE_A_SHOP`] live within [`STREET_REACH`] for every shop open
    /// there, or in the block itself for every shop open in it (six hundred
    /// people over a podium keep its shops, however many the office street
    /// around it has), the shortest first, [`STREET_LETS_PER_DAY`] a day. The
    /// first of all is a grocer where [`SHOP_REACH_PEOPLE`] have no food
    /// shop within [`SHOP_REACH`] (Hong Kong's Mid-Levels grew to 4,000
    /// people with not one shop); else a kind that pays its way in town, the
    /// one the street has fewest of. What stands on shelves or goes up
    /// across town does not matter here: that is the market's own letting
    /// (`let_units`), which left shopfronts empty for days in streets of a
    /// thousand people because a dozen grocers were being built elsewhere.
    pub(super) fn let_to_the_street(&mut self) {
        let hosts = self.hosts_to_let();
        let sells_food = |k: BusinessKind| k.recipe().outputs.iter().any(|(r, _)| matches!(r, crate::market::Resource::Groceries | crate::market::Resource::BakedGoods));
        let spot = |b: &Building| self.lots.get(b.lot).map(|l| l.center);
        let mut shops: Vec<(Vec2, BusinessKind)> = Vec::new();
        let mut homes: Vec<(Vec2, usize)> = Vec::new();
        for b in self.buildings.values().filter(|b| b.operating()) {
            let Some(p) = spot(b) else { continue };
            if let Some(z) = b.business().filter(|z| !z.closed && fits_shopfront(z.kind)) {
                shops.push((p, z.kind));
            }
            if !b.residents.is_empty() {
                homes.push((p, b.residents.len()));
            }
        }
        let people = |p: Vec2, r: f32| homes.iter().filter(|h| h.0.distance(p) <= r).map(|h| h.1).sum::<usize>();
        // Each host: where it is, its empty shopfront, the people in it and
        // around it.
        let streets: Vec<(BuildingId, usize, Vec2, [usize; 3])> = hosts
            .iter()
            .filter_map(|h| {
                let b = self.buildings.get(*h).filter(|b| b.land_use == LandUse::Residential && b.homes > 0 && LetClass::of(b) == LetClass::Street)?;
                let i = b.units.iter().position(|u| u.vacant() && u.shopfront)?;
                let p = spot(b)?;
                Some((*h, i, p, [b.residents.len(), people(p, STREET_REACH), people(p, SHOP_REACH)]))
            })
            .collect();
        let mut let_to: Vec<(BuildingId, usize, BusinessKind, usize)> = Vec::new();
        let mut passed: Vec<BuildingId> = Vec::new();
        while let_to.len() < STREET_LETS_PER_DAY {
            let best = streets
                .iter()
                .filter(|s| !passed.contains(&s.0))
                .filter_map(|&(h, i, p, [own, near, reach])| {
                    let no_food = reach >= SHOP_REACH_PEOPLE && !shops.iter().any(|(q, k)| sells_food(*k) && q.distance(p) <= SHOP_REACH);
                    let open = |r: f32| shops.iter().filter(|(q, _)| q.distance(p) <= r).count();
                    // (A tenant stands where its host does.)
                    let short = |people: usize, r: f32| people as i64 - ((open(r) + 1) * PEOPLE_A_SHOP) as i64;
                    let short = short(near, STREET_REACH).max(short(own, 1.0));
                    (no_food || short >= 0).then_some((no_food, short, h, i, p, reach))
                })
                .max_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(b.2.cmp(&a.2)));
            let Some((no_food, _, h, i, p, reach)) = best else { break };
            passed.push(h);
            let kind = if no_food {
                BusinessKind::Grocery
            } else {
                let near = |k: BusinessKind| shops.iter().filter(|(q, s)| *s == k && q.distance(p) <= STREET_REACH).count();
                let jobs = self.buildings[h].units[i].jobs;
                let menu = self.shopfront_menu(h, jobs, UnitRole::Shop);
                let best = menu.iter().filter_map(|k| self.pays_its_way(*k).map(|c| (near(*k), c, *k))).min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
                let Some((_, _, k)) = best else { continue };
                k
            };
            shops.push((p, kind));
            let_to.push((h, i, kind, if no_food { reach } else { 0 }));
        }
        for (host, i, kind, alone) in let_to {
            let mut z = Business::new(kind, self.buildings[host].units[i].jobs);
            let name = &self.buildings[host].name;
            z.origin = Some(if alone > 0 { format!("Opened under {name}: {alone} people live around here and there was no food shop in walking reach.") } else { format!("Opened under {name}, for the people who live on this street.") });
            if self.open_tenant(host, i, z, None).is_some() {
                self.economy.market.tenants_let_total += 1;
            }
        }
    }

    /// [r42-density] Takings over costs of a kind of shop, where its places
    /// in town earn enough for another ([`super::develop::COVER_TO_EXPAND`]).
    fn pays_its_way(&self, kind: BusinessKind) -> Option<f32> {
        if kind.is_eat_or_go_out() && self.economy.population < crate::leisure::MIN_TOWN {
            return None;
        }
        self.economy.cover_of(kind).filter(|c| *c >= super::develop::COVER_TO_EXPAND)
    }

    /// [tenants] A business that has outgrown its units (fully staffed,
    /// its trade paying its way, cash for the fit-out) takes the next empty
    /// unit of its kind in its building: a shop a shopfront, the rest a
    /// floor. One a building a day, [`GROWS_PER_DAY`] in all.
    pub(super) fn grow_into_units(&mut self) {
        let hosts: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.vacant_units() > 0 && b.operating()).map(|(id, _)| id).collect();
        let mut grown = 0;
        for host in hosts {
            if grown >= GROWS_PER_DAY {
                break;
            }
            let mut who: Vec<(Occupant, BuildingId)> = Vec::new();
            // [malls] A mall's own store keeps its one unit: the rest is let.
            if self.buildings[host].business().is_some() && !self.buildings[host].plot.form.is_some_and(|f| f.is_mall()) {
                who.push((Occupant::Main, host));
            }
            who.extend(self.tenants_of(host).into_iter().map(|t| (Occupant::Tenant(t), t)));
            for (occ, bid) in who {
                let b = &self.buildings[bid];
                let Some(z) = b.business() else { continue };
                if z.closed || z.days_open < 3 || b.jobs == 0 || b.workers.len() < b.jobs as usize || self.economy.cover_of(z.kind).is_none_or(|c| c < super::develop::COVER_TO_EXPAND) {
                    continue;
                }
                // [r42-density] It fills the floor it has first.
                if self.posts_room(bid) > 0 {
                    continue;
                }
                let shop = fits_shopfront(z.kind);
                let money = z.money;
                let h = &self.buildings[host];
                let Some(i) = h.units.iter().position(|u| u.vacant() && u.shopfront == shop) else { continue };
                let cost = super::relocate::move_cost(h.units[i].jobs) * 0.5;
                if money < cost * 2.0 {
                    continue;
                }
                let jobs = h.units[i].jobs;
                self.buildings[host].units[i].occupant = occ;
                if occ == Occupant::Main {
                    self.buildings[host].recompute_capacity();
                } else {
                    self.buildings[bid].jobs += jobs;
                }
                self.transfer(Account::Business(bid), Account::Outside, cost, Kind::Building);
                self.events.push(SimEvent::BuildingChanged(host));
                grown += 1;
                self.economy.market.units_taken_total += 1;
                break;
            }
        }
    }

    /// [tenants] The building's own business shut for good while others
    /// rent units in it: its units are to let and the building stands
    /// (pulled down only when nobody is left in it).
    pub(super) fn vacate_main(&mut self, bid: BuildingId) {
        self.set_business(bid, None);
        let tick = self.clock.tick;
        if let Some(b) = self.buildings.get_mut(bid) {
            for u in b.units.iter_mut().filter(|u| u.occupant == Occupant::Main) {
                (u.occupant, u.post_m2) = (Occupant::Vacant, 0.0);
                u.vacant_since = tick;
            }
            b.recompute_capacity();
        }
        self.events.push(SimEvent::BuildingChanged(bid));
    }

    /// [tenants] An empty unit within reach of `from` that a business of
    /// `kind` and about `jobs` jobs could move into (a shopfront for a
    /// shop, upper floors for the rest; at least half its jobs): the
    /// nearest, ties by key.
    pub(super) fn vacant_unit_near(&self, from: Vec2, kind: BusinessKind, jobs: u16, reach: f32) -> Option<(BuildingId, usize)> {
        let shop = fits_shopfront(kind);
        if !shop && kind != BusinessKind::Office {
            return None;
        }
        self.buildings
            .iter()
            .filter(|(_, b)| b.vacant_units() > 0 && b.operating() && !b.is_derelict())
            .filter_map(|(id, b)| {
                let i = b.units.iter().position(|u| u.vacant() && u.shopfront == shop && u.jobs * 2 >= jobs)?;
                let d = self.lots.get(b.lot)?.center.distance(from);
                (d <= reach).then_some((d, id, i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id, i)| (id, i))
    }
}
