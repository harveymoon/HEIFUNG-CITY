//! Power: plants and the allocation of supply to buildings.

use super::*;

/// [grid-weather] One hour of [`World::grid_day_ahead`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridHour {
    pub hour: u8,
    pub temp_c: f32,
    pub demand_mw: f32,
    pub import_price: f32,
    pub export_price: f32,
}

/// What a row of the plant table is: a plant of a kind or a battery.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridAsset {
    Plant(PowerPlantKind),
    Battery(BatteryKind),
    /// [r13-leftovers] A waste-to-energy incinerator (`crate::waste`): its
    /// MW were in the supply but in no row of the table.
    Incinerator,
}

/// One plant or battery as the Power window's table and the remote API's
/// power section show it: what it puts out, what it costs, what it does to
/// the air and the ears. Read from the world and its history, so the UI
/// and the API cannot disagree.
#[derive(Clone, Debug)]
pub struct PlantRow {
    pub id: BuildingId,
    pub name: String,
    pub asset: GridAsset,
    /// Output now, MW (a battery: its flow, positive delivering, negative
    /// charging).
    pub now_mw: f32,
    /// Nameplate (a battery: its fastest rate), MW.
    pub capacity_mw: f32,
    /// Mean output over the last 24 recorded hours, MW (a battery: what it
    /// delivered).
    pub mean_mw: f32,
    pub upkeep_per_day: f32,
    /// Upkeep spread over the energy of the last 24 hours, per MWh: what
    /// the city pays for each MWh it gets from this plant. `None` when it
    /// made (or gave back) next to nothing.
    pub cost_per_mwh: Option<f32>,
    /// CO2 over a day at the last 24 hours' rate, tonnes.
    pub co2_t_per_day: f32,
    /// Smog at the fence now, `0..1` (the kind's figure times how hard it runs).
    pub air: f32,
    /// Noise at the fence while running, dB(A); `None` while it stands idle.
    pub noise_db: Option<f32>,
    /// Land-value cone: radius, weight (`PowerPlantKind::pollution`).
    pub nuisance: (f32, f32),
    /// A battery's charge and capacity, MWh.
    pub charge_mwh: f32,
    pub capacity_mwh: f32,
    pub derelict: bool,
    /// Still clearing the lot or being built: not on the grid yet.
    pub pending: bool,
    /// [plant-groups] The plants this row stands for (just `id`, or every
    /// member of a Sunfield or Wind Park), their lots and their lot area.
    pub members: Vec<BuildingId>,
    pub lots: Vec<LotId>,
    pub area_m2: f32,
}

impl World {
    /// Place a power plant on a lot, paying from the treasury. Whatever grew
    /// there is bought out and pulled down: the city outranks the market.
    pub fn build_power(&mut self, lot_id: LotId, kind: PowerPlantKind) -> Result<BuildingId, String> {
        // [review] The same site checks as the preview (it re-implemented
        // them and missed the thickness check: heavy plants on kerb strips).
        if let Some(problem) = self.placement_problem(crate::services::Placeable::Plant(kind), lot_id) {
            return Err(problem);
        }
        let lot = self.lots.get(lot_id).ok_or("no such lot")?;
        self.power_site(lot_id, kind)?;
        // [clarity] Solar and wind are priced by the lot they fill;
        // [plant-scale] coal, nuclear and geothermal by the site, capped.
        let scale = kind.size_scale(lot.area());
        let cost = kind.cost_at(scale);
        if self.economy.treasury < cost {
            return Err(format!("the treasury has {:.0}; {} here costs {:.0}", self.economy.treasury, crate::names::a(kind.label()), cost));
        }
        self.take_over_lot(lot_id, kind.label())?;
        self.economy.debit_item(Flow::Construction, cost, Item::Named(kind.label().to_string()));
        let name = format!("{} {}", match kind {
            PowerPlantKind::Coal => "Blackridge",
            PowerPlantKind::Solar => "Solar Array",
            PowerPlantKind::Wind => "Westerly",
            PowerPlantKind::Nuclear => "Calder",
            PowerPlantKind::Hydro => "Millrace",
            PowerPlantKind::Tidal => "Tiderace",
            PowerPlantKind::Geothermal => "Hotwell",
        }, self.rng.random_range(1..9));
        let jobs = kind.jobs_at(scale);
        let id = self.place_special(lot_id, name, jobs, jobs / 2, |b| {
            b.plant = Some(kind);
            b.plant_scale = kind.sized_when_built().then_some(scale);
        });
        // [r19-civic] It goes up as a building site first.
        self.start_civic_site(id);
        self.clear_for_light_works(id, kind.merges_with_neighbours());
        // [r17-goods] A nuclear plant waits for its fuel convoy.
        if kind == PowerPlantKind::Nuclear {
            self.nuclear_plant_built(lot_id);
        }
        self.refresh_power();
        Ok(id)
    }

    /// Place a grid battery on a lot, paying from the treasury; it starts
    /// empty and fills from the next surplus. Like a plant, it buys out
    /// whatever grew there and works once the old building is cleared.
    pub fn build_battery(&mut self, lot_id: LotId, kind: BatteryKind) -> Result<BuildingId, String> {
        let what = crate::services::Placeable::Battery(kind);
        if let Some(problem) = self.placement_problem(what, lot_id) {
            return Err(problem);
        }
        self.take_over_lot(lot_id, kind.label())?;
        self.economy.debit_item(Flow::Construction, kind.build_cost(), Item::Named(kind.label().to_string()));
        let name = format!("{} {}", ["Ampere Cell", "Volta Bank", "Gridvault"][kind as usize], self.rng.random_range(1..9));
        let id = self.place_special(lot_id, name, kind.jobs(), 0, |b| b.battery = Some(Battery::new(kind)));
        // [r19-civic] It goes up as a building site first.
        self.start_civic_site(id);
        self.clear_for_light_works(id, true);
        self.refresh_power();
        Ok(id)
    }

    /// Solar fields, wind farms and battery yards are light works: posts,
    /// masts and cabinets on a levelled yard. What stood on the lot is
    /// cleared before they go in, at once, instead of standing as a
    /// demolition site for a day; that site drew the old building where the
    /// player had just bought a solar farm (it read as "a green building")
    /// while the plant already fed the grid. Heavy plants keep the clearing.
    fn clear_for_light_works(&mut self, id: BuildingId, light: bool) {
        if light && self.buildings.get(id).is_some_and(|b| b.demolition.is_some()) {
            self.finish_demolition(id);
        }
    }

    /// [clarity] How much of its kind's nameplate a plant is: its lot's
    /// area over the reference for solar and wind; [plant-scale] the size
    /// fixed when it was built for coal, nuclear, geothermal, [freight]
    /// hydro and tidal (1 for one from an older save, built at the fixed
    /// size).
    pub fn plant_scale(&self, b: &Building) -> f32 {
        let Some(k) = b.plant else { return 1.0 };
        if k.sized_when_built() {
            return b.plant_scale.unwrap_or(1.0);
        }
        self.lots.get(b.lot).map_or(1.0, |l| k.size_scale(l.area()))
    }

    /// [clarity] A plant's own nameplate output (scaled by its lot).
    pub fn plant_capacity_mw(&self, b: &Building) -> f32 {
        // [plant-groups] times the shared-connection bonus of its group.
        self.plant_capacity_mw_with(b, self.plant_group_bonus(b))
    }

    /// `plant_capacity_mw` with the group bonus already known.
    fn plant_capacity_mw_with(&self, b: &Building, bonus: f32) -> f32 {
        b.plant.map_or(0.0, |k| k.capacity_mw() * self.plant_scale(b) * bonus)
    }

    /// [review] A plant's group bonus out of `plant_group_bonuses` (a plant
    /// not in the table, such as one being cleared, works it out alone).
    fn bonus_of(&self, bonuses: &HashMap<BuildingId, f32>, id: BuildingId, b: &Building) -> f32 {
        match bonuses.get(&id) {
            Some(x) => *x,
            None => self.plant_group_bonus(b),
        }
    }

    /// [clarity] A plant's own daily upkeep (scaled by its lot).
    pub fn plant_upkeep(&self, b: &Building) -> f32 {
        b.plant.map_or(0.0, |k| k.upkeep_at(self.plant_scale(b)))
    }

    /// Every plant and battery as a table row, plants in kind order then
    /// batteries, each group by name.
    pub fn plant_rows(&self) -> Vec<PlantRow> {
        let mut rows: Vec<PlantRow> = Vec::new();
        let bonuses = self.plant_group_bonuses();
        for (id, b) in self.buildings.iter() {
            let log = self.economy.history.plant(id);
            let mean = log.map_or(0.0, |l| l.mean_mw(24));
            let pending = b.construction.is_some();
            if let Some(k) = b.plant {
                let bonus = self.bonus_of(&bonuses, id, b);
                let now = self.plant_dispatched_mw_with(b, bonus);
                let mean = if log.is_some_and(|l| !l.hours.is_empty()) { mean } else { now };
                let capacity = self.plant_capacity_mw_with(b, bonus);
                rows.push(PlantRow {
                    id,
                    name: b.name.clone(),
                    asset: GridAsset::Plant(k),
                    now_mw: now,
                    capacity_mw: capacity,
                    mean_mw: mean,
                    upkeep_per_day: self.plant_upkeep(b),
                    cost_per_mwh: (mean > 0.05).then(|| self.plant_upkeep(b) / (mean * 24.0)),
                    co2_t_per_day: mean * 24.0 * k.co2_t_per_mwh(),
                    air: k.air_index() * (now / capacity.max(0.01)).clamp(0.0, 1.0),
                    noise_db: (now > 0.0).then(|| k.noise_db()),
                    nuisance: k.pollution_at(if k.sized_when_built() { self.plant_scale(b) } else { 1.0 }),
                    charge_mwh: 0.0,
                    capacity_mwh: 0.0,
                    derelict: b.is_derelict(),
                    pending,
                    members: vec![id],
                    lots: vec![b.lot],
                    area_m2: self.lots.get(b.lot).map_or(0.0, |l| l.area()),
                });
            } else if let Some(bat) = &b.battery {
                let k = bat.kind;
                let given = log.map_or(0.0, |l| { let n = l.hours.len().min(24); l.hours.iter().skip(l.hours.len() - n).map(|x| x.max(0.0)).sum::<f32>() });
                rows.push(PlantRow {
                    id,
                    name: b.name.clone(),
                    asset: GridAsset::Battery(k),
                    now_mw: bat.flow_mw,
                    capacity_mw: k.max_mw(),
                    mean_mw: given / 24.0,
                    upkeep_per_day: k.upkeep_per_day(),
                    cost_per_mwh: (given > 1.0).then(|| k.upkeep_per_day() / given),
                    co2_t_per_day: 0.0,
                    air: 0.0,
                    noise_db: (bat.flow_mw.abs() > 0.05).then(|| k.noise_db()),
                    nuisance: (0.0, 0.0),
                    charge_mwh: bat.charge_mwh,
                    capacity_mwh: k.capacity_mwh(),
                    derelict: b.is_derelict(),
                    pending: pending || b.demolition.is_some(),
                    members: vec![id],
                    lots: vec![b.lot],
                    area_m2: self.lots.get(b.lot).map_or(0.0, |l| l.area()),
                });
            }
        }
        let mut rows = self.fold_group_rows(rows);
        // [r13-leftovers] The incinerators, from their disposal records.
        for (&id, site) in self.society.trash.disposal.sites.iter() {
            let Some(b) = self.buildings.get(id) else { continue };
            let Some(svc) = b.service.filter(|s| s.kind == crate::services::ServiceKind::Incinerator) else { continue };
            let capacity = crate::waste::site_capacity(svc.kind, svc.tier) * crate::waste::MWH_PER_T / 24.0;
            let mwh = if site.mwh_yesterday > 0.0 { site.mwh_yesterday } else { site.mwh_today };
            let upkeep = svc.kind.upkeep_per_day(svc.tier) + site.cost_yesterday;
            rows.push(PlantRow {
                id,
                name: b.name.clone(),
                asset: GridAsset::Incinerator,
                now_mw: site.mw,
                capacity_mw: capacity,
                mean_mw: mwh / 24.0,
                upkeep_per_day: upkeep,
                cost_per_mwh: (mwh > 1.0).then(|| upkeep / mwh),
                co2_t_per_day: 0.0,
                air: 0.0,
                noise_db: None,
                nuisance: (0.0, 0.0),
                charge_mwh: 0.0,
                capacity_mwh: 0.0,
                derelict: b.is_derelict(),
                pending: b.construction.is_some() || b.demolition.is_some(),
                members: vec![id],
                lots: vec![b.lot],
                area_m2: self.lots.get(b.lot).map_or(0.0, |l| l.area()),
            });
        }
        let order = |a: &GridAsset| match a {
            GridAsset::Plant(k) => k.index(),
            GridAsset::Incinerator => 99,
            GridAsset::Battery(k) => 100 + *k as usize,
        };
        rows.sort_by(|a, b| order(&a.asset).cmp(&order(&b.asset)).then(a.name.cmp(&b.name)));
        rows
    }

    /// Can a plant of `kind` stand on this lot? `Ok` carries the share of
    /// nameplate the site supports: hydro scales with the current, geothermal
    /// with the hot spot's heat, everything else 1. The Buildings tool calls
    /// this to show where the water and hot-ground plants may go.
    pub fn power_site(&self, lot_id: LotId, kind: PowerPlantKind) -> Result<f32, String> {
        self.power_site_on(self.lots.get(lot_id).ok_or("no such lot")?, kind)
    }

    /// [free-placement] [`World::power_site`] for a lot that may not be
    /// made yet (a site on unzoned ground).
    pub fn power_site_on(&self, lot: &Lot, kind: PowerPlantKind) -> Result<f32, String> {
        use crate::power::PlantSite;
        match kind.site() {
            PlantSite::Anywhere => Ok(1.0),
            PlantSite::River => {
                let (_, current, _) = self.landscape.river_beside(&lot.polygon, 30.0).ok_or("a hydro plant needs a river or stream beside the lot")?;
                if current < crate::landscape::MIN_HYDRO_CURRENT {
                    return Err(format!("the water here is too slow ({current:.1} m/s); hydro needs {:.1} m/s", crate::landscape::MIN_HYDRO_CURRENT));
                }
                Ok((current / 1.6).clamp(0.5, 1.4))
            }
            PlantSite::Coast => {
                if self.landscape.on_coast(&lot.polygon, 40.0) {
                    Ok(1.0)
                } else {
                    Err("a tidal plant must stand on the sea shore".into())
                }
            }
            PlantSite::HotSpot => self.landscape.hot_spot_at(lot.center).map(|h| h.heat).ok_or_else(|| "no hot ground under this lot: look for the steaming vents".to_string()),
        }
    }

    /// What a plant puts on the grid this hour: nameplate, times what the
    /// weather and the hour allow, times what its site supports. Zero for
    /// a derelict plant or any other building.
    pub fn plant_output_mw(&self, b: &Building) -> f32 {
        let Some(kind) = b.plant else { return 0.0 };
        // Derelict, or still being built (the lot still being cleared for it).
        if b.is_derelict() || !b.operating() {
            return 0.0;
        }
        self.plant_output_mw_with(b, kind, self.plant_group_bonus(b))
    }

    /// `plant_output_mw` of a working plant with its group bonus known.
    fn plant_output_mw_with(&self, b: &Building, kind: PowerPlantKind, bonus: f32) -> f32 {
        let site = self.power_site(b.lot, kind).unwrap_or(0.0);
        // [dams] A hydro plant waiting for its wall makes nothing.
        // [r17-goods] A nuclear plant without its fuel makes nothing.
        let fuel = if self.plant_fuelled(b) { 1.0 } else { 0.0 };
        self.plant_capacity_mw_with(b, bonus) * self.plant_availability(b) * site * self.dam_share(b) * fuel
    }

    /// [grid-weather] The wind and sun a plant at `p` would get: the map's
    /// wind field and sun factor there ([`crate::weather::SiteResource`]).
    pub fn site_resource_at(&self, p: Vec2) -> crate::weather::SiteResource {
        crate::weather::SiteResource::at(&self.landscape, p)
    }

    /// [grid-weather] What a plant's site gives it: the resource at its
    /// lot's centre for wind and solar, open ground for the rest.
    pub fn plant_resource(&self, b: &Building) -> crate::weather::SiteResource {
        match b.plant {
            Some(PowerPlantKind::Wind | PowerPlantKind::Solar) => self.lots.get(b.lot).map_or_else(Default::default, |l| self.site_resource_at(l.center)),
            _ => Default::default(),
        }
    }

    /// [grid-weather] Share of a plant's nameplate the weather, the hour and
    /// its site allow right now (before the hydro and geothermal site
    /// factor of [`Self::power_site`]).
    pub fn plant_availability(&self, b: &Building) -> f32 {
        let Some(kind) = b.plant else { return 0.0 };
        kind.availability(&self.weather, self.clock.day_fraction(), self.plant_resource(b))
    }

    /// [grid-weather] Share of nameplate a plant of `kind` on a lot at `p`
    /// would make right now (for the placement preview): wind on the map's
    /// wind there, solar on the sun.
    pub fn kind_availability_at(&self, kind: PowerPlantKind, p: Vec2) -> f32 {
        kind.availability(&self.weather, self.clock.day_fraction(), self.site_resource_at(p))
    }

    /// [grid-weather] The hour of the day now, `0..24`, as the grid reads it.
    pub fn grid_hour(&self) -> f32 {
        self.clock.day_fraction() * 24.0
    }

    /// [grid-weather] The next 24 hours on the grid from the top of this
    /// hour, if the weather holds (the temperature follows the day's swing):
    /// the city's demand and the regional prices. For the Power window's
    /// sparkline and the remote API.
    pub fn grid_day_ahead(&self) -> Vec<GridHour> {
        let base = crate::power::DemandBase::of(self.buildings.values());
        let now = self.clock.hour() as u32;
        (0..24)
            .map(|k| {
                let hour = (now + k) % 24;
                let h = hour as f32;
                let temp = if k == 0 { self.weather.temp_c } else { self.weather.temp_at(h) };
                GridHour { hour: hour as u8, temp_c: temp, demand_mw: base.at(h, temp), import_price: crate::power::import_price(h, temp), export_price: crate::power::export_price(h, temp) }
            })
            .collect()
    }

    /// [batteries] Today's price thresholds for the batteries: the regional
    /// prices of every hour of the day, at the temperature the day's swing
    /// gives it (this hour's at the air now).
    ///
    /// [sweep-sim] The other hours use the predicted temperature on
    /// purpose: an operator sets tomorrow's charge plan from the forecast,
    /// not from weather nobody has seen yet, so a cold snap that beats the
    /// forecast can catch the packs half full. That is the intended play,
    /// not a shortcut.
    pub fn price_bands_today(&self) -> crate::power::PriceBands {
        let now = self.clock.hour() as u32;
        let prices: Vec<f32> = (0..24u32)
            .map(|h| {
                let temp = if h == now { self.weather.temp_c } else { self.weather.temp_at(h as f32) };
                crate::power::import_price(h as f32, temp)
            })
            .collect();
        crate::power::PriceBands::of(&prices)
    }

    /// What a plant actually ran at this hour: its output less its share of
    /// any curtailment (surplus with nowhere to go; every plant turns down
    /// by the same share). This is what the plant table and its record show.
    pub fn plant_dispatched_mw(&self, b: &Building) -> f32 {
        self.plant_output_mw(b) * self.dispatched_share()
    }

    /// `plant_dispatched_mw` with the group bonuses worked out together
    /// (`plant_group_bonuses`).
    pub(super) fn plant_dispatched_mw_by(&self, bonuses: &HashMap<BuildingId, f32>, id: BuildingId, b: &Building) -> f32 {
        self.plant_dispatched_mw_with(b, self.bonus_of(bonuses, id, b))
    }

    /// `plant_dispatched_mw` with the plant's group bonus known.
    fn plant_dispatched_mw_with(&self, b: &Building, bonus: f32) -> f32 {
        let out = match b.plant {
            Some(kind) if !b.is_derelict() && b.operating() => self.plant_output_mw_with(b, kind, bonus),
            _ => 0.0,
        };
        out * self.dispatched_share()
    }

    /// The share of their output the plants ran at this hour (1 less the
    /// curtailed share).
    fn dispatched_share(&self) -> f32 {
        let p = &self.economy.power;
        if p.supply_mw > 0.0 { ((p.supply_mw - p.curtailed_mw) / p.supply_mw).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// Whether a battery on this building takes part in the grid: built,
    /// not still clearing the lot, not run down.
    fn battery_online(b: &Building) -> bool {
        b.battery.is_some() && b.operating() && !b.is_derelict()
    }

    /// The hour on the grid: [`Self::dispatch_power`] with the batteries
    /// run, the money booked and the dark hours counted.
    pub(super) fn allocate_power(&mut self) {
        self.dispatch_power(true);
    }

    /// The grid redone in the middle of an hour (a plant or battery was
    /// placed): who is powered is updated, but no battery moves energy, no
    /// money changes hands and no dark hour is counted; the hour is booked
    /// once, on the hour.
    pub(super) fn refresh_power(&mut self) {
        self.dispatch_power(false);
    }

    /// Share the hour's supply out. The plants' output meets demand; a
    /// surplus charges the batteries, then is sold to the regional grid up
    /// to its export line; a shortfall drains the batteries, then is bought
    /// from the regional grid up to its import line ([`crate::power::dispatch`]).
    /// What is left is shared highest tier first, so cheap districts brown
    /// out first. Buildings whose power state changes are redrawn.
    fn dispatch_power(&mut self, hourly: bool) {
        let mut supply: f32 = 0.0;
        let mut plants = 0;
        let mut by_kind = [0.0f32; 7];
        let bonuses = self.plant_group_bonuses();
        for (id, b) in self.buildings.iter() {
            if let Some(kind) = b.plant {
                if !b.is_derelict() && b.operating() {
                    let mw = self.plant_output_mw_with(b, kind, self.bonus_of(&bonuses, id, b));
                    supply += mw;
                    by_kind[kind.index()] += mw;
                    plants += 1;
                }
            }
        }
        self.economy.power.supply_by_kind = by_kind;
        // [r5-trash] What the incinerators burn goes on the grid too.
        supply += self.waste_mw();
        // [grid-weather] Demand follows the hour and the weather.
        let (hour, temp) = (self.grid_hour(), self.weather.temp_c);
        let demand: f32 = self.buildings.values().map(|b| crate::power::demand_at(b, hour, temp)).sum::<f32>() + 0.0; // sum of nothing is -0.0
        let (import_price, export_price) = (crate::power::import_price(hour, temp), crate::power::export_price(hour, temp));
        // Batteries, in slot order (deterministic); each takes or gives the
        // same share of its own headroom.
        let mut batteries = 0;
        let (mut room, mut available, mut capacity, mut stored_out) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for b in self.buildings.values().filter(|b| Self::battery_online(b)) {
            let bat = b.battery.as_ref().expect("battery_online: a battery");
            room += bat.room_mw();
            available += bat.available_mw();
            stored_out += bat.charge_mwh.max(0.0) * crate::power::BATTERY_DISCHARGE_EFF;
            capacity += bat.kind.capacity_mwh();
            batteries += 1;
        }
        // [batteries] The day's price curve sets the rule for the hour.
        let bands = self.price_bands_today();
        let mode = bands.mode(import_price);
        // [r19-fix1] Morning and day: the charge is kept for the evening
        // peak (`power::peak_reserve`); charging goes on. In the evening
        // peak it is spread over the hours left of it
        // (`power::peak_hours_left`), not poured out in its first hour.
        let reserved = crate::power::peak_reserve(hour);
        let all_available = available;
        let available = if reserved {
            0.0
        } else if let Some(left) = crate::power::peak_hours_left(hour) {
            available.min(stored_out / left)
        } else {
            available
        };
        let d = crate::power::dispatch_tou(supply, demand, room, available, mode);
        // Every battery gives the same share of what it could give.
        let give_share = if all_available > 0.0 { (d.discharge_mw / all_available).min(1.0) } else { 0.0 };
        let savings = d.battery_savings(import_price, export_price);
        let total_flow = d.charge_mw + d.discharge_mw;
        let mut stored = 0.0f32;
        let mut relit = Vec::new();
        for (id, b) in self.buildings.iter_mut() {
            let shown = b.battery.as_ref().map(|bat| bat.status());
            if !Self::battery_online(b) {
                if let Some(bat) = b.battery.as_mut() {
                    bat.flow_mw = 0.0;
                }
                if shown != b.battery.as_ref().map(|bat| bat.status()) {
                    relit.push(id);
                }
                continue;
            }
            let bat = b.battery.as_mut().expect("battery_online: a battery");
            let flow = if d.charge_mw > 0.0 {
                -bat.room_mw() * d.charge_share
            } else {
                bat.available_mw() * give_share
            };
            if hourly {
                bat.run_hour(flow);
                if total_flow > 0.0 {
                    bat.savings_today += savings * flow.abs() / total_flow;
                }
            } else {
                bat.flow_mw = flow;
            }
            stored += bat.charge_mwh;
            // The status lights show fifths of charge and the flow: redraw
            // when they change, not every hour.
            if shown != Some(bat.status()) {
                relit.push(id);
            }
        }
        for id in relit {
            self.events.push(SimEvent::BuildingChanged(id));
        }
        let imported = d.imported_mw;
        if hourly {
            self.economy.power.import_cost_today += imported * import_price;
            self.economy.power.export_income_today += d.exported_mw * export_price;
            self.economy.power.battery_savings_today += savings;
        }
        {
            let p = &mut self.economy.power;
            p.import_price = import_price;
            p.export_price = export_price;
            p.exported_mw = d.exported_mw;
            p.curtailed_mw = d.curtailed_mw;
            p.batteries = batteries;
            p.battery_capacity_mwh = capacity;
            p.battery_charge_mwh = stored + 0.0;
            p.battery_in_mw = d.charge_mw;
            p.battery_out_mw = d.discharge_mw;
            p.battery_mode = mode;
            p.price_bands = bands;
            p.battery_grid_charge_mw = d.grid_charge_mw;
            if hourly {
                p.battery_savings_hour = if batteries > 0 { savings } else { 0.0 };
            }
        }
        // A surplus serves everyone (the rest went to the batteries and the
        // export line); a shortfall shares what came in.
        let delivered = supply + d.discharge_mw + imported - d.grid_charge_mw;
        let served = if demand > 0.0 { (delivered / demand).min(1.0) } else { 1.0 };
        let order = self.power_order(hour, temp);
        let shares = share_out(&order, served);
        let mut unpowered = 0;
        for ((id, _), powered) in order.into_iter().zip(shares) {
            let b = &mut self.buildings[id];
            b.powered = powered;
            if powered < crate::power::UNPOWERED_BELOW {
                if hourly {
                    b.unpowered_hours_today = b.unpowered_hours_today.saturating_add(1);
                }
                unpowered += 1;
            }
        }
        // [r10-chunk-hitch] No `BuildingChanged` for a building whose share
        // of power moved: its look does not change (window lights follow
        // power live, `render/lights.rs`), and the event redrew its whole
        // street block: ~1,600 a morning at 38k, most of the chunk redraws.
        let p = &mut self.economy.power;
        p.supply_mw = supply;
        p.demand_mw = demand;
        p.imported_mw = imported;
        p.served = served;
        p.plants = plants;
        p.unpowered_buildings = unpowered;
        if !hourly {
            return;
        }
        if p.served < 0.98 {
            p.brownout_hours_today += 1;
        }
        // People in the dark notice.
        let tick = self.clock.tick;
        let ids: Vec<CitizenId> = self.citizens.keys().collect();
        for cid in ids {
            let Some(inside) = self.citizens[cid].inside else { continue };
            let powered = self.buildings.get(inside).map_or(1.0, |b| b.powered);
            if powered < crate::power::UNPOWERED_BELOW {
                let name = self.buildings[inside].name.clone();
                let c = &mut self.citizens[cid];
                c.mood = (c.mood - 0.012).max(0.0);
                // [concerns] Every dark hour counts (once a day each).
                self.concerns.said(tick, cid, c, crate::concerns::Concern::Power, 0.4, format!("Sat in the dark at {name}. No power."));
                if self.rng.random_bool(0.04) {
                    c.thought = "The power is out again.".to_string();
                    c.remember(tick, format!("Sat in the dark at {name}. No power."));
                }
            }
        }
    }

    /// Who is powered first in a shortfall, with each one's draw this hour.
    /// [r18-hunger] The food chain and the food sellers first, whatever
    /// their tier: on Harvey's day-81 city the evening shortfall browned out
    /// the grocers (shops under cheap flats) and took up to three quarters
    /// of the groceries they could make while 7,000 were hungry. Then the
    /// highest tier first, so cheap districts brown out first, the biggest
    /// draw first within a tier.
    pub(super) fn power_order(&self, hour: f32, temp: f32) -> Vec<(BuildingId, f32)> {
        let mut order: Vec<(BuildingId, bool, crate::buildings::Tier, f32)> = self
            .buildings
            .iter()
            .map(|(id, b)| (id, b.business().is_some_and(|z| !z.closed && super::food_need::feeds_people(z.kind)), b.tier, crate::power::demand_at(b, hour, temp)))
            .collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(b.3.total_cmp(&a.3)));
        order.into_iter().map(|(id, _, _, d)| (id, d)).collect()
    }

    /// The lots of the plant field `id` belongs to: `id`'s own lot plus every
    /// finished plant of the same kind reachable through parcels that
    /// touch ([`super::plant_groups::lots_touch`]: an edge, or a lot line a
    /// couple of metres wide, never a road), sorted by lot id (so
    /// the first is the same for every member: the field's anchor). Only
    /// kinds that [merge](PowerPlantKind::merges_with_neighbours) form
    /// fields; for anything else, a site under construction or demolition,
    /// or a plant with no neighbour, the result is just its own lot (empty
    /// for a building that does not exist).
    pub fn plant_cluster(&self, id: BuildingId) -> Vec<LotId> {
        let Some(b) = self.buildings.get(id) else { return Vec::new() };
        let finished = |b: &Building| b.operating();
        let kind = match b.plant {
            Some(k) if k.merges_with_neighbours() && finished(b) => k,
            _ => return vec![b.lot],
        };
        let candidates: Vec<LotId> = self.buildings.values().filter(|o| o.plant == Some(kind) && finished(o) && self.lots.contains_key(o.lot)).map(|o| o.lot).collect();
        let mut field = vec![b.lot];
        let mut next = 0;
        while next < field.len() {
            let here = &self.lots[field[next]].polygon;
            next += 1;
            for &l in &candidates {
                if !field.contains(&l) && super::plant_groups::lots_touch(here, &self.lots[l].polygon, &self.roads) {
                    field.push(l);
                }
            }
        }
        field.sort();
        field
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zoning::LandUse;

    fn square(x0: f32, y0: f32, s: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x0 + s, y0), Vec2::new(x0 + s, y0 + s), Vec2::new(x0, y0 + s)]
    }

    /// A town with homes, a coal plant and a battery: the coal plant's
    /// surplus charges the battery, the rest is exported and paid for at
    /// midnight; with the plant run down the battery carries the town before
    /// anything is imported. Per-plant records follow, all of it survives a
    /// save and load, and a save without any of it loads.
    #[test]
    fn batteries_soak_up_surplus_exports_pay_and_shortfalls_drain_first() {
        let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Industrial);
        w.add_zone(square(-200.0, 10.0, 190.0), LandUse::Residential);
        w.economy.treasury = 1e6;
        let ind: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Industrial).map(|(id, _)| id).collect();
        let res: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential).map(|(id, _)| id).collect();
        let big = ind.iter().copied().max_by(|a, b| w.lots[*a].area().total_cmp(&w.lots[*b].area())).unwrap();
        let coal = w.build_power(big, PowerPlantKind::Coal).expect("coal plant");
        let spot = res.iter().copied().find(|&l| w.lots[l].area() >= BatteryKind::Medium.min_area()).expect("a lot for a battery");
        let bat = w.build_battery(spot, BatteryKind::Medium).expect("battery placed");
        assert!(w.build_battery(spot, BatteryKind::Small).unwrap_err().contains("bulldoze"), "a battery is the city's own");
        assert_eq!(demand_mw(&w.buildings[bat]), 0.0);
        for &l in res.iter().filter(|&&l| l != spot).take(4) {
            w.build_on(l);
        }
        let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
        for id in ids {
            w.finish_construction(id);
        }
        w.buildings[bat].demolition = None;
        assert_eq!(w.economy.power.export_income_today, 0.0, "placing books no hour");
        // An hour of surplus: the battery takes its fill rate, the rest goes out.
        w.allocate_power();
        let p = w.economy.power.clone();
        assert_eq!(p.batteries, 1);
        assert!(p.supply_mw > p.demand_mw);
        assert!((p.battery_in_mw - BatteryKind::Medium.max_mw()).abs() < 1e-3, "{p:?}");
        assert!(p.exported_mw > 0.0 && p.imported_mw == 0.0 && p.served >= 1.0);
        let charge = w.buildings[bat].battery.as_ref().unwrap().charge_mwh;
        assert!((charge - BatteryKind::Medium.max_mw() * crate::power::BATTERY_CHARGE_EFF).abs() < 1e-3);
        assert!(p.export_price > 0.0 && p.export_price < p.import_price);
        assert!((p.export_income_today - p.exported_mw * p.export_price).abs() < 1e-2);
        // Midnight pays the exports into the ledger.
        w.daily_update();
        assert!((w.economy.ledger.yesterday_of(Flow::GridExport) - p.export_income_today).abs() < 1e-2, "the day closed with the export income on its books");
        assert_eq!(w.economy.power.export_income_today, 0.0);
        // The plant runs down: in a dear hour the battery carries the load
        // before any import ([batteries]: the evening peak).
        w.buildings[coal].condition = 0.1;
        // [r19-fix1] An evening one: the morning keeps the charge for the peak.
        let dear = (0..24u64).find(|h| {
            let t = w.weather.temp_at(*h as f32);
            !crate::power::peak_reserve(*h as f32) && crate::power::import_price(*h as f32, t) >= w.price_bands_today().dear
        });
        let dear = dear.expect("a dear hour");
        w.clock.tick = (w.clock.day() * 24 + dear) * 60;
        w.weather.temp_c = w.weather.temp_at(dear as f32);
        w.allocate_power();
        let p = w.economy.power.clone();
        assert_eq!(p.battery_mode, crate::power::BatteryMode::Deliver, "{p:?}");
        assert!(p.battery_out_mw > 0.0, "{p:?}");
        assert!(p.battery_savings_today > 0.0, "delivering in a dear hour spares imports");
        assert_eq!(p.exported_mw, 0.0);
        if p.demand_mw > p.battery_out_mw + 1e-3 {
            assert!(p.imported_mw > 0.0, "the rest is imported");
        } else {
            assert_eq!(p.imported_mw, 0.0, "nothing bought while the battery covers it");
        }
        assert!(w.buildings[bat].battery.as_ref().unwrap().charge_mwh < charge);
        // Records per plant and battery.
        w.record_hour();
        let log = w.economy.history.plant(bat).expect("the battery has a record");
        assert_eq!(log.level.len(), 1);
        assert!(log.hours[0] > 0.0, "discharging shows as output");
        assert!(w.economy.history.plant(coal).is_some());
        let h = w.economy.history.hours.back().unwrap();
        assert!(h.battery_out_mw > 0.0 && h.battery_capacity_mwh == BatteryKind::Medium.capacity_mwh());
        // Save and load keep it; a save without the battery field loads.
        let ron = w.to_ron().unwrap();
        let back = World::from_ron(&ron).unwrap();
        assert_eq!(back.buildings[bat].battery, w.buildings[bat].battery);
        assert_eq!(back.economy.history.plants, w.economy.history.plants);
        let old = ron.replace("battery: None,", "");
        let old = World::from_ron(&old).expect("a save without the battery field loads");
        assert_eq!(old.buildings.values().filter(|b| b.battery.is_some()).count(), 1);
    }

    /// [batteries] A town short of power with a battery: over a day the
    /// battery buys in the cheap night hours, holds through the middle of
    /// the day and gives back in the evening peak, so it saves money; the
    /// per-day figure lands in the history and the battery's own books.
    #[test]
    fn batteries_buy_cheap_at_night_and_deliver_in_the_evening_peak() {
        let mut w = World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(-390.0, 10.0, 380.0), LandUse::Residential);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Commercial);
        w.economy.treasury = 1e6;
        let res: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Residential).map(|(id, _)| id).collect();
        let spot = res.iter().copied().find(|&l| w.lots[l].area() >= BatteryKind::Medium.min_area()).expect("a lot for a battery");
        let bat = w.build_battery(spot, BatteryKind::Medium).expect("battery placed");
        w.buildings[bat].demolition = None;
        let lots: Vec<LotId> = w.lots.iter().filter(|(id, l)| l.usable() && *id != spot).map(|(id, _)| id).collect();
        for l in lots {
            w.build_on(l);
        }
        let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
        for id in ids {
            w.finish_construction(id);
        }
        let bands = w.price_bands_today();
        assert!(bands.worth_storing(), "{bands:?}");
        let day0 = w.clock.day();
        let mut modes = Vec::new();
        let mut charged_at_night = false;
        let mut delivered_dear = false;
        for h in 0..24u64 {
            w.clock.tick = (day0 * 24 + h) * 60;
            w.weather.temp_c = w.weather.temp_at(h as f32);
            w.allocate_power();
            let p = w.economy.power.clone();
            modes.push(p.battery_mode);
            // [r19-fix1] The morning and the day keep the charge for the
            // evening peak.
            if crate::power::peak_reserve(h as f32) {
                assert_eq!(p.battery_out_mw, 0.0, "hour {h}: held for the peak: {p:?}");
            }
            match p.battery_mode {
                crate::power::BatteryMode::Charge => {
                    assert!(p.import_price <= bands.cheap + 1e-4);
                    charged_at_night |= p.battery_grid_charge_mw > 0.0;
                }
                crate::power::BatteryMode::Deliver => delivered_dear |= p.battery_out_mw > 0.0,
                crate::power::BatteryMode::Hold => {
                    // Holding: nothing given while the import line covers it.
                    if p.imported_mw < crate::power::GRID_IMPORT_MW - 1e-3 {
                        assert_eq!(p.battery_out_mw, 0.0, "hour {h}: {p:?}");
                    }
                }
            }
            w.record_hour();
        }
        let count = |m| modes.iter().filter(|x| **x == m).count();
        assert_eq!(count(crate::power::BatteryMode::Charge), crate::power::ARBITRAGE_HOURS, "{modes:?}");
        assert_eq!(count(crate::power::BatteryMode::Deliver), crate::power::ARBITRAGE_HOURS, "{modes:?}");
        assert!(charged_at_night, "it bought on cheap power");
        assert!(delivered_dear, "it gave back in the peak");
        let saved = w.economy.power.battery_savings_today;
        assert!(saved > 0.0, "the round trip paid: {saved}");
        let own = w.buildings[bat].battery.as_ref().unwrap().savings_today;
        assert!((own - saved).abs() < 1e-2, "one battery has all of it: {own} vs {saved}");
        let hist: f32 = w.economy.history.hours.iter().map(|h| h.battery_savings).sum();
        assert!((hist - saved).abs() < 1e-2, "the hours add up: {hist} vs {saved}");
        w.daily_update();
        assert_eq!(w.economy.power.battery_savings_today, 0.0);
        assert!((w.buildings[bat].battery.as_ref().unwrap().savings_yesterday - own).abs() < 1e-3);
    }
}

/// [r37-people] (audit #70) Who gets what in a shortfall: the `served` share
/// (0..1) of what `order` needs together (`World::power_order`, the first
/// kept longest), each building its whole need while it lasts, the one at
/// the edge the rest, everyone after it nothing. The share (0..1) of each,
/// in order. The one share-out: the grid's every tick and the Power map's
/// replay of the worst hour (`world/power_map.rs`).
///
/// [r42-hkbugs] (B17) With everything served everyone has full power,
/// whatever 2,363 needs added up in f32 come to: the last in line (a park
/// drawing 0.02 MW) got what the rounding of 1,010 MW left, 41%.
pub fn share_out(order: &[(BuildingId, f32)], served: f32) -> Vec<f32> {
    if served >= 1.0 {
        return vec![1.0; order.len()];
    }
    let mut remaining = served.max(0.0) as f64 * order.iter().map(|&(_, need)| need.max(0.0) as f64).sum::<f64>();
    order
        .iter()
        .map(|&(_, need)| {
            let need = need as f64;
            if need <= 0.0 {
                1.0
            } else if remaining >= need {
                remaining -= need;
                1.0
            } else {
                let p = remaining / need;
                remaining = 0.0;
                p as f32
            }
        })
        .collect()
}

#[cfg(test)]
mod share_out_tests {
    use super::*;

    /// [r42-hkbugs] (B17) A big city's rounding browns nobody out while the
    /// grid serves everything, and a shortfall still cuts the last in line.
    #[test]
    fn a_full_grid_leaves_nobody_short_and_a_shortfall_cuts_the_last_in_line() {
        let order: Vec<(BuildingId, f32)> = (0..2363).map(|i| (BuildingId::default(), if i < 1100 { 0.7 } else if i < 2362 { 0.16 } else { 0.02 })).collect();
        // Added up and taken off again in f32, as it was done, these needs
        // leave the park at the end nothing.
        let demand: f32 = order.iter().map(|o| o.1).sum();
        let left = order[..2362].iter().fold(demand + 1e-3, |left, o| left - o.1);
        assert!(left <= 0.0, "{left} of {demand} MW");
        // All of it delivered, and all but what rounding takes off.
        for delivered in [demand, demand.next_down()] {
            let shares = share_out(&order, delivered / demand);
            assert!(shares.iter().all(|s| *s >= crate::world::power_map::FULL_SHARE), "the park gets {:?} of its need", shares.last());
        }
        let short = share_out(&order, 0.9);
        assert!(short[0] == 1.0 && *short.last().unwrap() == 0.0);
        let got: f64 = short.iter().zip(&order).map(|(s, o)| *s as f64 * o.1 as f64).sum();
        let need: f64 = order.iter().map(|o| o.1 as f64).sum();
        assert!((got / need - 0.9).abs() < 1e-6, "a tenth short: {}", got / need);
        assert_eq!(short.iter().filter(|s| **s > 0.0 && **s < 1.0).count(), 1, "one building at the edge");
    }
}
