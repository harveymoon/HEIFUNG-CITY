//! Industry on the land: which sub-zone a new industrial lot takes, the
//! player's bias for an area, the ground industry fouls and the land value
//! it costs, the logistics trade, and the truck and bus lots where idle
//! fleets park.
//!
//! Hooks elsewhere (kept to one line each):
//! - `develop.rs`: `build_on` asks [`World::pick_industrial_business`];
//!   `splat_building` calls [`World::splat_industry`]; strip 3 calls
//!   [`World::splat_contamination`]; rents and tiers read
//!   [`World::lot_value`] (land value as the lot's land use feels it).
//! - `mod.rs`: `tick` runs [`World::industry_hourly`] after the hourly
//!   economy and [`World::industry_daily`] after the daily update; arrived
//!   lorries go through [`World::lorry_arrived`].
//! - `market.rs`: `ship` sends the truck from [`World::fleet_origin`].
//! - `buses.rs`: a depot's room grows by [`World::depot_overflow`].

use super::*;
use crate::ground::{self, GroundSample};
use crate::industry::{self, IndustryBias, IndustryKind, IndustrySite};
use crate::ports::PortKind;
use crate::story_defs::IndustryPolicy;
use crate::vehicle::VehicleModel;

/// A truck that has delivered parks at a truck and bus lot with room
/// within this distance, else drives back to the business it came from.
pub const FLEET_REACH: f32 = 700.0;
/// Lorries parked this many ticks (18 hours) go home at night.
pub const FLEET_NIGHT_HOME_AFTER: u64 = 18 * 60;
/// A business within this distance of a lot with parked trucks sends its
/// loads out in one of those trucks.
pub const FLEET_SHARE_REACH: f32 = 800.0;
/// Ground per truck bay, square metres.
pub const FLEET_BAY_M2: f32 = 90.0;
/// Oil wells within this distance supply a refinery; without any (or a
/// shipping port for crude by sea) no refinery is developed.
pub const CRUDE_REACH: f32 = 1200.0;
/// A bus depot may park its overflow at truck and bus lots this close.
pub const DEPOT_OVERFLOW_REACH: f32 = 450.0;
/// Handling fees a container yard or fleet lot earns per filled job-hour.
pub const HANDLING_PER_JOB_HOUR: f32 = 2.0;
/// Fee per parked truck per hour.
pub const BAY_FEE_PER_HOUR: f32 = 0.5;
/// Contamination this strong takes this much land value (and scales down).
pub const CONTAMINATION_VALUE_PENALTY: f32 = 0.6;
/// The most area biases kept; the oldest go first.
pub const MAX_INDUSTRY_BIASES: usize = 256;

/// Where the player sets an industry bias: one lot, or an area.
#[derive(Clone, Debug, PartialEq)]
pub enum IndustryArea {
    Lot(LotId),
    Polygon(Vec<Vec2>),
}

pub(super) fn near(d: f32, full: f32, none: f32) -> f32 {
    1.0 - ((d - full) / (none - full)).clamp(0.0, 1.0)
}

/// Seconds a lorry stands at the kerb unloading after a delivery.
pub const UNLOAD_SECONDS: f32 = 90.0;
/// Seconds a lorry with no road anywhere waits before trying again.
pub const STRANDED_RETRY_SECONDS: f32 = 120.0;

/// An empty lorry on its way to park, home or out of town: no load, no
/// price, and fuel as the marker (rubble trucks also run empty, as parts).
/// `from` is the lorry's home business, `to` where it is going (null: out
/// of town by the edge).
pub fn is_return_trip(c: &Cargo) -> bool {
    c.amount == 0.0 && c.price == 0.0 && c.resource == Resource::Fuel
}

/// The cargo of an empty lorry going from wherever it is to `to`.
pub fn return_cargo(home: BuildingId, to: BuildingId) -> Cargo {
    Cargo { from: home, to, resource: Resource::Fuel, amount: 0.0, price: 0.0 }
}

impl World {
    // ── the ground ──────────────────────────────────────────────────────────

    /// The static ground (fertility, oil, rock, sand, water) at a point.
    pub fn ground_at(&self, p: Vec2) -> GroundSample {
        ground::sample(&self.landscape, p)
    }

    /// The ground over a lot, averaged over its outline.
    pub fn lot_ground(&self, lot: LotId) -> Option<GroundSample> {
        let l = self.lots.get(lot)?;
        Some(ground::sample_area(&self.landscape, l.center, &l.polygon))
    }

    /// Land value as the lot's own land use feels it: homes by a power plant
    /// lose more than the grid shows, industry less.
    /// [dirty-industry] Less again next to dirty industry, by how much the
    /// lot's building (or its land use) minds it ([`ADJACENCY_VALUE_HIT`]).
    pub fn lot_value(&self, lot: LotId) -> f32 {
        let Some(l) = self.lots.get(lot) else { return 0.3 };
        let base = self.land_value.for_use(l.center, l.land_use);
        // [r34-offroad] A lot on a gravel road or dirt track is worth no more
        // than the Low tier's land (`tracks::TRACK_LOT_CAP`).
        let base = if !self.way_surfaces.is_empty() && self.roads.try_segment(l.front_segment).is_some_and(|s| s.is_track()) { base.min(super::tracks::TRACK_LOT_CAP) } else { base };
        if self.dirty.is_empty() {
            return base;
        }
        let who = l.building.and_then(|b| self.neighbour_use(b)).unwrap_or(crate::industry::Neighbour::Land(l.land_use));
        let e = self.dirt_exposure_at(l.center, who, l.building);
        (base - super::ADJACENCY_VALUE_HIT * e).max(0.0)
    }

    // ── the player's bias ───────────────────────────────────────────────────

    /// The bias covering `p`: `Some(Some(kind))` forces a kind, `Some(None)`
    /// says "let the ground decide" over an older bias, `None` no bias.
    pub fn industry_bias_at(&self, p: Vec2) -> Option<Option<IndustryKind>> {
        self.industry_bias
            .iter()
            .rev()
            .find(|b| b.polygon.len() >= 3 && point_in_polygon(p, &b.polygon))
            .map(|b| b.kind)
            // [districts] a district's industry policy, under any drawn bias
            // [r25-stories] (a painted district's only: the city story's
            // dial does not turn every works in the city to its trade, as
            // Eco Village's farming would)
            .or_else(|| self.districts.at(p).and_then(|d| d.industry).map(Some))
    }

    /// Set (or with `None` clear) the industry sub-zone of one lot or of
    /// every lot in an area. New industrial buildings there take the kind
    /// whatever the ground says; standing industry of another kind retools
    /// on the spot (stock dropped, money kept). The bias belongs to the
    /// ground, not to the parcel, so it survives the lots being recut.
    /// Returns the number of buildings that retooled.
    pub fn set_industry_bias(&mut self, area: IndustryArea, kind: Option<IndustryKind>) -> Result<usize, String> {
        let polygon = match area {
            IndustryArea::Lot(l) => self.lots.get(l).ok_or("no such lot")?.polygon.clone(),
            IndustryArea::Polygon(p) => p,
        };
        if polygon.len() < 3 {
            return Err("an industry area needs at least three corners".into());
        }
        self.industry_bias.push(IndustryBias { polygon: polygon.clone(), kind });
        if self.industry_bias.len() > MAX_INDUSTRY_BIASES {
            let extra = self.industry_bias.len() - MAX_INDUSTRY_BIASES;
            self.industry_bias.drain(..extra);
        }
        let Some(kind) = kind else { return Ok(0) };
        let ids: Vec<BuildingId> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.land_use == LandUse::Industrial && !b.is_power() && !b.depot && b.rail.is_none() && b.port.is_none())
            .filter(|(_, b)| b.business().is_some_and(|z| z.kind.industry() != Some(kind) && z.kind != BusinessKind::Parking && crate::pressure::PressureKind::of_business(z.kind).is_none()))
            .filter(|(_, b)| self.lots.get(b.lot).is_some_and(|l| point_in_polygon(l.center, &polygon)))
            .map(|(id, _)| id)
            .collect();
        let mut n = 0;
        for id in ids {
            let lot = self.buildings[id].lot;
            let Some(site) = self.industry_site(lot) else { continue };
            let roll = self.rng.random::<f32>();
            // [r25-empireind] A drawn area retools no works to a trade the
            // story bars there (a smelter area over the Empire District
            // leaves its works as they are; light trades of the kind only,
            // the fish trades only on the water: `trade_fits`).
            let options: Vec<(BusinessKind, f32)> = industry::business_weights(kind, &site).into_iter().filter(|(b, _)| self.trade_fits(lot, *b)).collect();
            let Some(bk) = industry::pick_business(&options, roll) else { continue };
            self.retool_business(id, bk, kind.max_floors());
            n += 1;
        }
        Ok(n)
    }

    /// [r32-econ] The one way a standing works changes trade (an industry
    /// area drawn over it, its district's sub-zone): the new business
    /// keeps the old one's money, shut state and bad days; the building is
    /// cut to `max_floors`, its look reseeded, its capacity refitted and
    /// its name fitted to the new trade.
    pub(in crate::world) fn retool_business(&mut self, id: BuildingId, kind: BusinessKind, max_floors: u8) {
        let Some(b) = self.buildings.get_mut(id) else { return };
        let jobs = b.jobs;
        let old = b.take_business();
        let mut bz = Business::new(kind, jobs);
        if let Some(old) = old {
            bz.money = old.money;
            bz.closed = old.closed;
            bz.broke_days = old.broke_days;
        }
        b.put_business(Some(bz));
        b.floors = b.floors.min(max_floors).max(1);
        b.seed = b.seed.wrapping_add(1);
        if b.construction.is_none() {
            b.recompute_capacity();
        }
        self.fit_business_name(id);
        self.events.push(SimEvent::BuildingChanged(id));
    }

    /// The industry sub-zone of a building, from its business.
    pub fn industry_of(&self, b: BuildingId) -> Option<IndustryKind> {
        self.buildings.get(b)?.business()?.kind.industry()
    }

    // ── choosing ────────────────────────────────────────────────────────────

    /// What the industry choice weighs on a lot. The surroundings come from
    /// [`SiteContext`], shared with the land survey's suitability layers so
    /// the map and the choice cannot drift apart.
    pub fn industry_site(&self, lot_id: LotId) -> Option<IndustrySite> {
        let lot = self.lots.get(lot_id)?;
        let c = lot.center;
        let ctx = self.site_context();
        Some(ctx.site(self, c, ground::sample_area(&self.landscape, c, &lot.polygon), self.contamination.over(c, &lot.polygon), Some(lot_id)))
    }

    /// The weight of each industry kind on a lot, in `IndustryKind::ALL`
    /// order, with the player's bias applied (a forced kind takes it all).
    pub fn industry_weights(&self, lot_id: LotId) -> Option<[f32; crate::industry::IndustryKind::COUNT]> {
        let site = self.industry_site(lot_id)?;
        let mut w = industry::weights(&site);
        if let Some(Some(k)) = self.industry_bias_at(self.lots[lot_id].center) {
            w = [0.0; crate::industry::IndustryKind::COUNT];
            w[k.index()] = 1.0;
        }
        // [r25-empireind] None of a kind the story bars outright.
        let pol = self.industry_policy(lot_id);
        for k in IndustryKind::ALL {
            if !pol.allows_kind(k) {
                w[k.index()] = 0.0;
            }
        }
        Some(w)
    }

    /// The business a new industrial building on `lot_id` hosts.
    pub(super) fn pick_industrial_business(&mut self, lot_id: LotId) -> Option<BusinessKind> {
        let site = self.industry_site(lot_id)?;
        let forced = self.industry_bias_at(self.lots[lot_id].center).flatten();
        let roll = self.rng.random::<f32>();
        // [tax] Each sub-zone's draw is scaled by how its tax line pulls,
        // and under an import duty by whether it makes what the town imports.
        let mut weights = industry::weights(&site);
        if !self.economy.taxes.is_standard() || self.economy.taxes.import_duty > 0.0 {
            for k in IndustryKind::ALL {
                weights[k.index()] *= self.economy.taxes.pull(crate::tax::TaxCategory::of_industry(k)) * self.economy.taxes.import_substitution(k);
            }
        }
        // [land-assembly] No strip mine on a plot too small for a pit.
        let small = self.lots[lot_id].area() < industry::STRIP_MINE_MIN_AREA;
        if small {
            weights[IndustryKind::Mining.index()] = 0.0;
        }
        let kind = forced.unwrap_or_else(|| industry::pick(&weights, roll));
        let roll = self.rng.random::<f32>();
        industry::pick_business(&industry::business_weights(kind, &site), roll).filter(|k| !(small && matches!(*k, BusinessKind::StripMine | BusinessKind::Quarry)))
    }

    /// [r25-empireind] The light trades that could open on `lot_id` where
    /// the story allows light industry only, each with the ground's weight
    /// for it: its kind's weight (`industry::weights`, the tax pull and the
    /// player's drawn bias as for any lot) times its share within the kind
    /// (`industry::business_weights`). A barred trade's share is dropped,
    /// not handed to the others, and only trades that fit the site
    /// ([`World::trade_fits`]: the fish trades on the water) are listed.
    fn light_options(&self, lot_id: LotId) -> Vec<(BusinessKind, f32)> {
        let Some(site) = self.industry_site(lot_id) else { return Vec::new() };
        let mut weights = industry::weights(&site);
        if !self.economy.taxes.is_standard() || self.economy.taxes.import_duty > 0.0 {
            for k in IndustryKind::ALL {
                weights[k.index()] *= self.economy.taxes.pull(crate::tax::TaxCategory::of_industry(k)) * self.economy.taxes.import_substitution(k);
            }
        }
        if self.lots[lot_id].area() < industry::STRIP_MINE_MIN_AREA {
            weights[IndustryKind::Mining.index()] = 0.0;
        }
        let pol = self.industry_policy(lot_id);
        if let Some(Some(k)) = self.industry_bias_at(self.lots[lot_id].center).filter(|k| k.is_some_and(|k| pol.allows_kind(k))) {
            weights = [0.0; IndustryKind::COUNT];
            weights[k.index()] = 1.0;
        }
        let mut out = Vec::new();
        for k in IndustryKind::ALL {
            let wk = weights[k.index()];
            if wk <= 0.0 || !pol.allows_kind(k) {
                continue;
            }
            let shares = industry::business_weights(k, &site);
            let total: f32 = shares.iter().map(|s| s.1.max(0.0)).sum();
            if total <= 0.0 {
                continue;
            }
            for (b, w) in shares {
                if w > 0.0 && self.trade_fits(lot_id, b) {
                    out.push((b, wk * w / total));
                }
            }
        }
        out
    }

    /// [r25-empireind] The light trades the market would open now
    /// anywhere (`World::kinds_viable`: a first one to try it, or more of
    /// a trade that pays and sells what it makes). Read once per builders'
    /// round (`develop.rs`); [`World::light_trades_viable`] for one lot.
    pub(super) fn light_trades_viable_anywhere(&self) -> Vec<BusinessKind> {
        let menu: Vec<BusinessKind> = crate::catalogue::INDUSTRIAL.iter().copied().filter(|k| k.industry().is_some() && IndustryPolicy::Light.allows(*k)).collect();
        self.kinds_viable(&menu, None)
    }

    /// [r25-empireind] [`World::light_trades_viable_anywhere`], of those
    /// that fit `lot_id` ([`World::trade_fits`]).
    pub(super) fn light_trades_viable(&self, lot_id: LotId) -> Vec<BusinessKind> {
        let mut v = self.light_trades_viable_anywhere();
        v.retain(|k| self.trade_fits(lot_id, *k));
        v
    }

    /// [r25-empireind] Has the player drawn an industry area over `lot_id`
    /// for a kind its story allows (the light pick keeps to it and does not
    /// wait on the market, as a drawn area does anywhere)?
    pub(super) fn light_bias(&self, lot_id: LotId) -> bool {
        let pol = self.industry_policy(lot_id);
        self.lots.get(lot_id).and_then(|l| self.industry_bias_at(l.center)).flatten().is_some_and(|k| pol.allows_kind(k))
    }

    /// [r25-empireind] Does a light industrial lot wait for now? Yes while
    /// the market wants none of the light trades that fit it and no drawn
    /// area asks for one (`viable`: [`World::light_trades_viable_anywhere`]).
    pub(super) fn light_lot_waits(&self, lot_id: LotId, viable: &[BusinessKind]) -> bool {
        !viable.iter().any(|k| self.trade_fits(lot_id, *k)) && !self.light_bias(lot_id)
    }

    /// [r25-empireind] The business a new works on `lot_id` opens as where
    /// the story allows light industry only (the Empire District). The
    /// pick follows demand, as a shop's does (`World::pick_business_kind`):
    /// among the light trades the market would open now
    /// ([`World::light_trades_viable`]), weighted by the ground
    /// ([`World::light_options`]); a viable trade the ground gives no
    /// weight still opens before none. Under a drawn area, its kind's light
    /// trades by the ground alone. With none viable (a player or a script
    /// building anyway; the builders' round waits instead), the light trade
    /// doing best, by its market cover, that fits the site. One draw, only
    /// here.
    pub(super) fn light_trade_for(&mut self, lot_id: LotId) -> Option<BusinessKind> {
        let options = self.light_options(lot_id);
        if self.light_bias(lot_id) && !options.is_empty() {
            let roll = self.rng.random::<f32>();
            return industry::pick_business(&options, roll);
        }
        let viable = self.light_trades_viable(lot_id);
        if !viable.is_empty() {
            let mut options: Vec<(BusinessKind, f32)> = options.into_iter().filter(|(b, _)| viable.contains(b)).collect();
            if options.is_empty() {
                options = viable.iter().map(|b| (*b, 1.0)).collect();
            }
            let roll = self.rng.random::<f32>();
            return industry::pick_business(&options, roll);
        }
        let e = &self.economy;
        crate::catalogue::INDUSTRIAL
            .iter()
            .copied()
            .filter(|k| k.industry().is_some() && !k.needs_site() && self.trade_fits(lot_id, *k))
            .max_by(|a, b| e.cover_of(*a).unwrap_or(1.0).total_cmp(&e.cover_of(*b).unwrap_or(1.0)))
    }

    // ── land value ──────────────────────────────────────────────────────────

    /// An industrial building's pull on the land: a nuisance by its kind
    /// (homes feel it most) and, where land is cheap, the lift of the jobs.
    pub(super) fn splat_industry(b: &mut LandValueBuilder, bld: &Building, c: Vec2) {
        if bld.is_power() {
            // Plants carry their own figures (`PowerPlantKind::pollution`).
            return;
        }
        // [economy] A fishing port smells like the fishing it is.
        let kind = bld.business().and_then(|z| z.kind.industry()).or_else(|| bld.port.filter(|p| p.is_fishing()).map(|_| IndustryKind::Fishing));
        let (r, w) = kind.map_or((220.0, 0.3), |k| k.nuisance());
        b.splat_nuisance(c, r, w);
        if let Some(k) = kind {
            let open = bld.operating() && bld.business().is_some_and(|z| !z.closed);
            if open {
                let (r, w) = k.lift();
                b.splat_lift(c, r, w);
            }
        }
    }

    /// Fouled ground is worth less to everyone.
    pub(super) fn splat_contamination(&self, b: &mut LandValueBuilder) {
        let c = &self.contamination;
        for (&i, &v) in &c.cells {
            if v < 0.02 {
                continue;
            }
            let (x, y) = (i as usize % c.n, i as usize / c.n);
            b.splat(c.cell_center(x, y), c.cell * 2.0, -CONTAMINATION_VALUE_PENALTY * v);
        }
    }

    // ── the hourly round ────────────────────────────────────────────────────

    /// Every hour after production: wells, refineries and coal plants foul
    /// the ground; farms yield by their soil and lose to contamination;
    /// container yards and fleet lots burn fuel and earn their fees.
    pub(super) fn industry_hourly(&mut self) {
        let ports: Vec<Vec2> = self.ports.working(PortKind::ShippingPort).into_iter().filter_map(|b| self.building_lot(b).map(|l| l.center)).collect();
        let yards: Vec<Vec2> = self.yards.iter().filter_map(|b| self.building_lot(*b).map(|l| l.center)).collect();
        if self.clock.hour() == 22 {
            self.send_parked_lorries_home();
        }
        // [dirty-industry] Who is dirty this hour, and how hard it works.
        self.refresh_dirty();
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            let b = &self.buildings[id];
            if !b.operating() || b.is_derelict() {
                continue;
            }
            let Some(lot) = self.lots.get(b.lot) else { continue };
            let (center, outline) = (lot.center, lot.polygon.clone());
            if let Some((r, a)) = b.plant.and_then(|k| k.ground_spill()) {
                // [plant-scale] More ash from a bigger plant.
                let s = b.plant_scale.unwrap_or(1.0).clamp(0.25, 4.0);
                self.contamination.add(center, r * s.sqrt(), a * s.sqrt());
                continue;
            }
            let Some(bz) = &b.business() else { continue };
            if bz.closed {
                continue;
            }
            let kind = bz.kind;
            let jobs = b.jobs;
            let staffing = if jobs == 0 { 0.0 } else { (b.workers.len() as f32 / jobs as f32).clamp(0.0, 1.0) * b.powered.clamp(0.0, 1.0) };
            if let Some((r, a)) = kind.spill() {
                if staffing > 0.0 {
                    self.contamination.add(center, r, a * staffing);
                }
            }
            let cap = jobs as f32 * staffing * crate::market::JOB_RATE;
            // [dirty-industry] The food chain next to dirty industry loses
            // output on top of what the soil does (`world/dirt.rs`).
            let neighbours = self.adjacency_output_factor(id);
            // The food chain loses its catalogue `soil_loss` share of output
            // to ground contamination; field crops follow the soil as well.
            let soil_loss = kind.row().soil_loss;
            match kind {
                _ if soil_loss > 0.0 => {
                    let contam = self.contamination.over(center, &outline);
                    let factor = neighbours
                        * if kind == BusinessKind::GrainFarm {
                            let g = ground::sample_area(&self.landscape, center, &outline);
                            (0.6 + 0.8 * g.fertility) * (1.0 - soil_loss * contam)
                        } else {
                            1.0 - soil_loss * contam
                        };
                    self.scale_output(id, kind, cap, jobs, factor);
                }
                _ if neighbours < 0.99 => self.scale_output(id, kind, cap, jobs, neighbours),
                BusinessKind::ContainerYard | BusinessKind::FleetLot => {
                    let per = kind.recipe().inputs.iter().find(|(r, _)| *r == Resource::Fuel).map_or(0.0, |x| x.1);
                    let need = per * cap;
                    let port = ports.iter().map(|p| near(p.distance(center), 80.0, 420.0)).fold(0.0, f32::max);
                    let yard = yards.iter().map(|p| near(p.distance(center), 80.0, 360.0)).fold(0.0, f32::max);
                    let bz = self.buildings[id].business_mut().expect("a plant: a business");
                    let got = if need > 0.0 { bz.take(Resource::Fuel, need) } else { 0.0 };
                    let fuelled = if need > 0.0 { got / need } else { 1.0 };
                    let handling = HANDLING_PER_JOB_HOUR * jobs as f32 * staffing * (0.5 + 0.5 * fuelled) * (1.0 + 0.5 * port + 0.3 * yard);
                    // [r15-money] A fleet lot's bays and handling are paid
                    // by the firms whose lorries stand in it (by bay, the
                    // handling shared out among them); a container yard's
                    // handling, and a lot's with no lorry in, by the
                    // shipping lines and hauliers from out of town.
                    let homes: Vec<BuildingId> = if kind == BusinessKind::FleetLot { bz.fleet_log.iter().map(|p| p.home).collect() } else { Vec::new() };
                    let bays = BAY_FEE_PER_HOUR * homes.len() as f32;
                    bz.revenue_today += handling + bays;
                    let payers: Vec<Account> = homes.iter().filter_map(|h| self.business_account(*h)).collect();
                    if payers.is_empty() {
                        self.transfer(Account::Outside, Account::Business(id), handling + bays, Kind::Fees);
                    } else {
                        let each = (handling + bays) / payers.len() as f32;
                        for p in payers {
                            self.transfer(p, Account::Business(id), each, Kind::Fees);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// This hour's output of `id` made `factor` times what production made
    /// (`cap` filled job-rate): spoiled below one, a bumper crop above,
    /// never past four days of stock.
    fn scale_output(&mut self, id: BuildingId, kind: BusinessKind, cap: f32, jobs: u16, factor: f32) {
        if (factor - 1.0).abs() <= 0.01 || cap <= 0.0 {
            return;
        }
        let Some(bz) = self.buildings[id].business_mut() else { return };
        for (res, per) in kind.recipe().outputs {
            let delta = per * cap * (factor - 1.0);
            if delta < 0.0 {
                bz.take(*res, -delta);
            } else {
                let ceiling = per * jobs as f32 * crate::market::JOB_RATE * 96.0;
                let room = (ceiling - bz.stock_of(*res)).max(0.0);
                bz.add(*res, delta.min(room));
            }
        }
    }

    /// Once a day: contamination seeps and fades; parks clean the ground
    /// and the neighbours of dirty industry feel it (`world/dirt.rs`).
    pub(super) fn industry_daily(&mut self) {
        self.contamination.daily();
        // [dirty-industry] Dust blows downwind, rivers carry it downstream.
        let wind = crate::weather::wind_dir(self.clock.tick) * self.weather.wind.clamp(0.0, 1.0);
        self.contamination.drift(wind, &self.landscape.rivers);
        self.daily_dirt();
    }

    // ── truck and bus lots ──────────────────────────────────────────────────

    /// Bays at a truck and bus lot: one per `FLEET_BAY_M2` of ground.
    pub fn fleet_bays_for(&self, lot: LotId) -> u16 {
        self.lots.get(lot).map_or(0, |l| (l.area() / FLEET_BAY_M2).clamp(4.0, 40.0) as u16)
    }

    /// Bays at a building that is a truck and bus lot, else zero.
    pub fn fleet_capacity(&self, b: BuildingId) -> u16 {
        match self.buildings.get(b) {
            Some(bld) if bld.business().is_some_and(|z| z.kind.is_truck_lot() && !z.closed) && bld.operating() => self.fleet_bays_for(bld.lot),
            _ => 0,
        }
    }

    /// Trucks parked at a lot (`Business::fleet_trucks`).
    pub fn fleet_parked(&self, b: BuildingId) -> u16 {
        self.buildings.get(b).and_then(|x| x.business()).map_or(0, |z| z.fleet_trucks)
    }

    fn fleet_inbound(&self) -> HashMap<BuildingId, u16> {
        let mut m: HashMap<BuildingId, u16> = HashMap::new();
        for car in self.traffic.cars.values() {
            if let Some(c) = car.cargo.as_ref().filter(|c| is_return_trip(c)) {
                *m.entry(c.to).or_default() += 1;
            }
        }
        m
    }

    /// The nearest truck and bus lot with a free bay within `reach` of `p`.
    pub fn fleet_lot_with_room(&self, p: Vec2, reach: f32) -> Option<BuildingId> {
        let inbound = self.fleet_inbound();
        self.buildings
            .iter()
            .filter(|(_, b)| b.business().is_some_and(|z| z.kind.is_truck_lot()))
            .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, l.center.distance(p))))
            .filter(|(id, d)| *d <= reach && self.fleet_parked(*id) + inbound.get(id).copied().unwrap_or(0) < self.fleet_capacity(*id))
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id)
    }

    /// Room a depot's buses have at truck and bus lots nearby, beyond the
    /// depot's own: a quarter of each lot's bays.
    pub fn depot_overflow(&self, depot: BuildingId) -> u32 {
        let Some(at) = self.building_lot(depot).map(|l| l.center) else { return 0 };
        self.buildings
            .iter()
            .filter(|(_, b)| b.business().is_some_and(|z| z.kind.is_truck_lot()))
            .filter(|(_, b)| self.lots.get(b.lot).is_some_and(|l| l.center.distance(at) <= DEPOT_OVERFLOW_REACH))
            .map(|(id, _)| (self.fleet_capacity(id) as u32 / 4).max(if self.fleet_capacity(id) > 0 { 2 } else { 0 }))
            .sum()
    }

    /// A lorry pulls into a truck and bus lot; its home and the time are
    /// logged so the longest-parked go home at night. Returns false when
    /// the lot is not a lot or is full.
    fn park_truck(&mut self, lot_building: BuildingId, home: BuildingId, model: VehicleModel) -> bool {
        let cap = self.fleet_capacity(lot_building);
        let tick = self.clock.tick;
        let Some(bz) = self.buildings.get_mut(lot_building).and_then(|b| b.business_mut()) else { return false };
        if !bz.kind.is_truck_lot() || bz.fleet_trucks >= cap {
            return false;
        }
        let before = fleet_bucket(bz.fleet_trucks, cap);
        bz.fleet_trucks += 1;
        bz.fleet_log.push(crate::market::ParkedLorry { home, since: tick, model });
        if fleet_bucket(bz.fleet_trucks, cap) != before {
            self.events.push(SimEvent::BuildingChanged(lot_building));
        }
        true
    }

    /// Take one lorry off a lot (the longest parked), if it has any.
    pub(super) fn unpark_truck(&mut self, lot_building: BuildingId) -> Option<crate::market::ParkedLorry> {
        let cap = self.fleet_capacity(lot_building);
        let bz = self.buildings.get_mut(lot_building)?.business_mut()?;
        if bz.fleet_trucks == 0 {
            return None;
        }
        let before = fleet_bucket(bz.fleet_trucks, cap);
        bz.fleet_trucks -= 1;
        // Saves from before the log have lorries without one.
        let lorry = if bz.fleet_log.is_empty() { crate::market::ParkedLorry { home: BuildingId::default(), since: 0, model: VehicleModel::default() } } else { bz.fleet_log.remove(0) };
        if fleet_bucket(bz.fleet_trucks, cap) != before {
            self.events.push(SimEvent::BuildingChanged(lot_building));
        }
        Some(lorry)
    }

    /// Where a truck carrying a load from `from` sets off: a truck and bus
    /// lot within `FLEET_SHARE_REACH` of the seller with a lorry parked takes
    /// the job (the longest-parked lorry leaves the lot), else the seller's
    /// own yard.
    pub(super) fn fleet_origin(&mut self, from: BuildingId) -> BuildingId {
        if self.truck_count() >= self.truck_cap() {
            return from;
        }
        let Some(at) = self.building_lot(from).map(|l| l.center) else { return from };
        let lot = self
            .buildings
            .iter()
            .filter(|(_, b)| b.business().is_some_and(|z| z.kind.is_truck_lot() && z.fleet_trucks > 0))
            .filter_map(|(id, b)| self.lots.get(b.lot).map(|l| (id, l.center.distance(at))))
            .filter(|(_, d)| *d <= FLEET_SHARE_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id);
        let Some(lot) = lot else { return from };
        self.unpark_truck(lot);
        lot
    }

    /// At night, lorries parked a long time (`FLEET_NIGHT_HOME_AFTER`) go
    /// home to their business, oldest first, so a lot never silts up.
    pub(super) fn send_parked_lorries_home(&mut self) {
        let tick = self.clock.tick;
        let lots: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.business().is_some_and(|z| z.kind.is_truck_lot() && z.fleet_trucks > 0)).map(|(id, _)| id).collect();
        for lot in lots {
            loop {
                let Some(oldest) = self.buildings[lot].business().and_then(|z| z.fleet_log.first().copied()) else { break };
                if tick.saturating_sub(oldest.since) < FLEET_NIGHT_HOME_AFTER {
                    break;
                }
                let home_ok = self.buildings.get(oldest.home).is_some_and(|h| h.operating() && !h.is_derelict());
                if !home_ok {
                    // Its business is gone: the lorry stays until a job comes.
                    break;
                }
                self.unpark_truck(lot);
                let cargo = return_cargo(oldest.home, oldest.home);
                if !self.drive_empty(lot, cargo, oldest.model) {
                    // No road home: it stays parked after all.
                    self.park_truck(lot, oldest.home, oldest.model);
                    break;
                }
            }
        }
    }

    /// A lorry on the road reached the end of its trip. The same vehicle
    /// stays: a loaded one hands over its load and stands at the kerb
    /// unloading (`UNLOAD_SECONDS`) before driving on to a truck lot, its
    /// business or out of town; an empty one parks at its lot, is back in
    /// its business's yard, or has reached the map edge. One with nowhere
    /// to go waits where it is and tries again: it never vanishes.
    pub(super) fn lorry_arrived(&mut self, car_id: CarId) {
        let at = self.traffic.cars.get(car_id).and_then(|c| c.cargo).map(|c| c.to).unwrap_or_default();
        self.lorry_arrived_here(car_id);
        // [K34] A lorry gone off the road with boxes aboard sets them down.
        self.boxes_check_truck(car_id, at);
    }

    fn lorry_arrived_here(&mut self, car_id: CarId) {
        // [r8] Into a depot's bays (or its gate queue), or a firm on a
        // forwarder's round.
        if self.box_lorry_arrived(car_id) {
            return;
        }
        // [r23-islands] At the quay with a load for a works barge: it goes
        // aboard and the lorry drives on.
        if let Some(quay) = self.barge_feeder_arrived(car_id) {
            let home = self.traffic.cars.get(car_id).and_then(|c| c.cargo).map_or(quay, |c| c.from);
            self.note_lorry(car_id, format!("unloaded onto the works barge at {}", self.place_label(quay)));
            let on = self.drive_lorry_on(car_id, quay, home);
            if let Some(c) = self.traffic.cars.get_mut(car_id) {
                if !on {
                    c.cargo = Some(return_cargo(home, quay));
                }
            }
            if self.traffic.cars.contains_key(car_id) {
                self.traffic.pull_in_queued(car_id, UNLOAD_SECONDS);
            }
            return;
        }
        let Some(car) = self.traffic.cars.get(car_id) else { return };
        let Some(cargo) = car.cargo else { return };
        if is_return_trip(&cargo) {
            // [K34] Boxes bound here come off; empties at a depot.
            self.boxes_drop(car_id, cargo.to);
        }
        let Some(car) = self.traffic.cars.get(car_id) else { return };
        let model = car.model;
        if is_return_trip(&cargo) {
            let home = cargo.from;
            // [ferry-islands] Back at an island's terminal: onto the car
            // ferry, home over the water.
            if self.island_pier_for(cargo.to) == Some(cargo.to) {
                self.note_lorry(car_id, format!("onto the car ferry at {}", self.place_label(cargo.to)));
                self.traffic.remove_car(car_id);
                self.ports.stats.lorries_ferried_today += 1;
                return;
            }
            if self.park_truck(cargo.to, home, model) {
                self.note_lorry(car_id, format!("parked at {} (in its lot)", self.place_label(cargo.to)));
                self.lorry_drives_in(car_id, cargo.to);
                return;
            }
            // Home in its own yard, or off the map at the edge.
            let at_home = cargo.to == home && self.buildings.contains_key(home) && self.fleet_capacity(home) == 0;
            if at_home || !self.buildings.contains_key(cargo.to) && self.at_map_edge(car_id) {
                let note = if at_home { format!("back in the yard of {}", self.place_label(home)) } else { "left town by road".to_string() };
                // [r19-flagsS] (FL21) Counted: a firm whose lorries keep
                // driving into its own yard opens a truck yard for them.
                if at_home {
                    self.lorry_home(home);
                }
                self.note_lorry(car_id, note);
                // [r25-flagsb] (PT30-16) In at its own gate, in sight; one
                // leaving town goes at the map edge.
                if at_home {
                    self.lorry_drives_in(car_id, home);
                } else {
                    self.traffic.remove_car(car_id);
                }
                return;
            }
            // A full lot (or a lorry stranded earlier): drive on.
            if !self.drive_lorry_on(car_id, cargo.to, home) && self.traffic.cars.contains_key(car_id) {
                // [r4-flags-sim] Stranded in a pocket with no road out: the
                // city lifts it out (its turn may come at a later retry).
                // [r5-fixes] So too one stranded for hours with no road
                // anywhere; meanwhile it shows as stranded, not unloading.
                self.rescue_trapped(car_id);
                self.traffic.pull_in_queued(car_id, STRANDED_RETRY_SECONDS);
                if let Some(c) = self.traffic.cars.get_mut(car_id) {
                    c.set_stranded();
                }
            }
            return;
        }
        let at = cargo.to;
        let home = cargo.from;
        // [K34] The boxes it brings: unpacked at a hub, emptied at the buyer.
        self.boxes_arrive(car_id, &cargo);
        self.deliver(cargo);
        // Unloading out front, then on its way; the next stop is set now so
        // the inspector shows where it goes.
        let on = self.drive_lorry_on(car_id, at, home);
        // (Parked at a truck lot it delivered to: off the road already.)
        if let Some(c) = self.traffic.cars.get_mut(car_id) {
            if !on {
                c.cargo = Some(return_cargo(home, at));
            }
        }
        // [K34] A box bought off it (or going for scrap) is taken there first.
        self.boxes_after_delivery(car_id, at, home);
        if self.traffic.cars.contains_key(car_id) {
            self.traffic.pull_in_queued(car_id, UNLOAD_SECONDS);
        }
    }

    /// [r25-flagsb] (PT30-16, Harvey: "then it just disappears when it gets
    /// there") A lorry at the kerb of the yard, depot or lot `b` it is done
    /// at leaves the road by driving in: off the road's books now, and
    /// drawn turning in at the gate onto the lot (`traffic::DriveIn`), so
    /// it is never seen to blink out on the carriageway.
    pub(super) fn lorry_drives_in(&mut self, car_id: CarId, b: BuildingId) {
        let Some(from) = self.traffic.cars.get(car_id).map(|c| c.pos) else { return };
        match self.building_lot(b).map(|l| l.center) {
            Some(c) => {
                // Onto the lot: toward its middle, a lorry's length and a
                // half past the kerb at least (not through to the far side).
                let d = c - from;
                let reach = d.length();
                let to = if reach > 1.0 { from + d / reach * reach.min(22.0) } else { c };
                self.traffic.remove_car_into(car_id, to);
            }
            None => {
                self.traffic.remove_car(car_id);
            }
        }
    }

    /// Has this car reached the far end of a road leaving the map? Its
    /// route ends on the exit lane, or on another lane of that carriageway
    /// that leads nowhere (`Traffic::drop_dead_end_changes` lets a car
    /// finish in its own lane rather than change lanes at the very edge).
    pub(super) fn at_map_edge(&self, car_id: CarId) -> bool {
        let Some(c) = self.traffic.cars.get(car_id) else { return true };
        let Some(&last) = c.route.last() else { return true };
        let lanes = &self.traffic.net.lanes;
        let segment = |l: crate::traffic::LaneId| match lanes.get(l as usize).map(|x| &x.kind) {
            Some(crate::traffic::LaneKind::Road { segment, .. }) => Some(*segment),
            _ => None,
        };
        let dead_end = lanes.get(last as usize).is_some_and(|l| l.next.is_empty());
        self.edge_exits(c.pos).iter().any(|&(lane, _)| lane == last || (dead_end && segment(lane).is_some() && segment(lane) == segment(last)))
    }

    /// Send the lorry standing at `at` on to a truck lot with room within
    /// `FLEET_REACH`, else its business, else any lot with room, else out
    /// of town, driving from where it stands. False when no road leads
    /// anywhere (it keeps standing).
    fn drive_lorry_on(&mut self, car_id: CarId, at: BuildingId, home: BuildingId) -> bool {
        // [ferry-islands] On an island with no road off it: back to the
        // terminal for the car ferry home.
        if let Some(t) = self.island_pier_for(at).filter(|t| *t != at) {
            if let Some((seg, pt)) = self.truck_stop(t) {
                if let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(seg, pt) {
                    if self.traffic.redirect(car_id, goal, s_end) {
                        self.traffic.cars[car_id].cargo = Some(return_cargo(home, t));
                        self.begin_leg(car_id);
                        self.car_departs_from(car_id, at);
                        return true;
                    }
                }
            }
        }
        let model = self.traffic.cars[car_id].model;
        let pos = self.building_lot(at).map(|l| l.center).unwrap_or(self.traffic.cars[car_id].pos);
        let home_ok = home != at && self.buildings.get(home).is_some_and(|h| h.operating() && !h.is_derelict());
        // [r8] A container lorry homed at a depot goes back to its bays
        // (with the empty it carries, or to wait for the next box).
        // [r19-port2] (Harvey F15) So does any lorry of a depot's own with
        // a free depot bay there: it parks on the lot, in sight.
        let to_bays = home_ok && self.containers.live && self.bay_depot(home).is_some() && (self.containers.trucks.contains_key(&car_id) || crate::vehicle::chassis_of(model.boxed).is_some() || self.park_free(home));
        // [r19-flagsS] (Harvey FL21) A firm's own truck yard, with room.
        let yard = if home_ok { self.truck_yard_of(home).filter(|y| self.fleet_parked(*y) < self.fleet_capacity(*y)) } else { None };
        // [r25-flagsb] (PT30-16) A mixer lorry goes back to its batching
        // plant for the next load (one from the plant out of town: back out
        // by road), never to a lorry park or a hub's lot.
        let mixer = model.body == crate::vehicle::BodyType::Mixer;
        let dest = if to_bays {
            home
        } else if mixer {
            if home_ok { home } else { BuildingId::default() }
        } else if let Some(y) = yard {
            y
        } else {
            self.fleet_lot_with_room(pos, FLEET_REACH)
                .or_else(|| home_ok.then_some(home))
                .or_else(|| self.fleet_lot_with_room(pos, f32::INFINITY))
                .unwrap_or_default()
        };
        if dest == at && self.park_truck(dest, home, model) {
            // Delivered to a truck lot with room: it parks right there.
            self.note_lorry(car_id, format!("parked at {} (in its lot)", self.place_label(dest)));
            self.lorry_drives_in(car_id, dest);
            return true;
        }
        if dest != at && self.buildings.contains_key(dest) {
            if let Some((seg, pt)) = self.truck_stop(dest) {
                if let Some((goal, s_end, _)) = self.traffic.net.nearest_lane_on(seg, pt) {
                    if self.traffic.redirect(car_id, goal, s_end) {
                        self.traffic.cars[car_id].cargo = Some(return_cargo(home, dest));
                        self.begin_leg(car_id);
                        self.car_departs_from(car_id, at);
                        return true;
                    }
                }
            }
        }
        if self.redirect_out(car_id) {
            self.traffic.cars[car_id].cargo = Some(return_cargo(home, BuildingId::default()));
            return true;
        }
        false
    }

    /// A truck reached the end of its trip (a lorry not on the road: the
    /// vehicle is gone and an empty one sets off from the stop). An empty one parks at its lot
    /// (or is home, back in its business's yard, or has left town); a
    /// loaded one delivers and then heads for a truck lot, its business, or
    /// out of town. No lorry ever just vanishes.
    #[cfg(test)]
    pub(super) fn truck_arrived(&mut self, cargo: Cargo, model: VehicleModel) {
        if is_return_trip(&cargo) {
            if self.park_truck(cargo.to, cargo.from, model) {
                return;
            }
            // Arrived at a full lot: home, or another lot, or away.
            if self.fleet_capacity(cargo.to) > 0 {
                self.send_truck_back(cargo.to, cargo.from, cargo.resource, model);
            }
            return;
        }
        let at = cargo.to;
        let home = cargo.from;
        let resource = cargo.resource;
        self.deliver(cargo);
        self.send_truck_back(at, home, resource, model);
    }

    /// Put an empty lorry on the road from `at` to `cargo.to` (or to the
    /// city edge when `cargo.to` is null). False when there is no route.
    fn drive_empty(&mut self, at: BuildingId, cargo: Cargo, model: VehicleModel) -> bool {
        let route = (|| {
            let (a_seg, a_pt) = self.truck_stop(at)?;
            let (b_seg, b_pt) = if self.buildings.contains_key(cargo.to) {
                self.truck_stop(cargo.to)?
            } else {
                let exit = self.entry_node_const()?;
                let node = self.roads.node(exit);
                (*node.segments.iter().find(|&&s| self.roads.segment(s).alive)?, node.pos)
            };
            self.traffic.net.find_route(a_seg, a_pt, b_seg, b_pt)
        })();
        match route {
            Some((lanes, s0, s1)) if !lanes.is_empty() => {
                let id = self.traffic.spawn_car(CitizenId::default(), Some(cargo), lanes, s0, s1, 7);
                self.traffic.cars[id].model = model;
                true
            }
            _ => false,
        }
    }

    /// Where an empty lorry goes after a delivery at `at`: a truck lot with
    /// room within `FLEET_REACH`, else its business wherever it is, else the
    /// nearest lot with room at any distance, else out of town by the edge.
    #[cfg(test)]
    fn send_truck_back(&mut self, at: BuildingId, home: BuildingId, resource: Resource, model: VehicleModel) {
        let Some(pos) = self.building_lot(at).map(|l| l.center) else { return };
        let home_ok = home != at && self.buildings.get(home).is_some_and(|h| h.operating() && !h.is_derelict());
        let dest = self
            .fleet_lot_with_room(pos, FLEET_REACH)
            .or_else(|| home_ok.then_some(home))
            .or_else(|| self.fleet_lot_with_room(pos, f32::INFINITY))
            .unwrap_or_default();
        if dest == at {
            self.park_truck(dest, home, model);
            return;
        }
        let _ = resource;
        let cargo = return_cargo(home, dest);
        if self.drive_empty(at, cargo, model) {
            return;
        }
        // No road there. A lot or business next door simply takes it in;
        // otherwise try the town edge.
        if self.buildings.contains_key(dest) {
            if !self.park_truck(dest, home, model) && dest != home {
                let out = return_cargo(home, BuildingId::default());
                self.drive_empty(at, out, model);
            }
        }
    }
}

/// Occupancy in quarters, so a lot is redrawn only when it visibly changes.
fn fleet_bucket(n: u16, cap: u16) -> u8 {
    if cap == 0 {
        0
    } else {
        ((n as f32 / cap as f32) * 4.0).round() as u8
    }
}

#[cfg(test)]
#[path = "industry_tests.rs"]
mod tests;
