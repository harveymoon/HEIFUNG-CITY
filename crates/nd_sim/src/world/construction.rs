//! Building sites: crews, materials and opening day; and demolition
//! sites: wrecking crews, rubble trucks and the cleared lot.

use super::*;
use super::market::TruckOrigin;
use crate::buildings::{Demolition, SiteBlock, SiteLoad};

/// [r19-flagsS] (Harvey FL15) How fast a crew works a site reached only by a
/// footpath or steps (no road to the door: everything carried up by hand
/// from the nearest street): a quarter longer than on the street.
pub const CARRY_PACE: f32 = 0.8;

/// [r19-flagsS] A site reached only on foot: how far and how high its crew
/// carries everything from the nearest street.
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedSite {
    pub street: String,
    pub metres: f32,
    pub climb_m: f32,
}

/// A site this far into its build is only groundworks: a bulldozed one is
/// cleared at once rather than demolished.
const GROUNDWORKS: f32 = 0.08;
/// [pt-growth] Sites are stepped in this many slots of ten minutes each.
pub(super) const SITE_SLOTS: u64 = 6;

/// [pt-growth] The ten-minute slot of the hour in which a site's crew
/// reports progress: a hash of the building, so neighbouring sites step
/// at different minutes.
pub(super) fn site_slot(id: BuildingId) -> u64 {
    use slotmap::Key;
    crate::hash::mix(id.data().as_ffi(), 0x5173_51DE) % SITE_SLOTS
}

/// Colour of the dump trucks hauling rubble away.
const RUBBLE_TRUCK_COLOR: u8 = 5;

/// [r14-materials] One stage of a site's materials (`World::site_materials`).
#[derive(Clone, Debug)]
pub struct SiteStage {
    pub stage: crate::catalogue::Stage,
    pub state: SiteStageState,
    /// The stage's bill: what it needs.
    pub bill: Vec<(Resource, f32)>,
    /// What has come for it.
    pub delivered: Vec<(Resource, f32)>,
    /// What is on the road to it.
    pub due: Vec<(Resource, f32)>,
    /// What is left of its pile on site.
    pub on_site: Vec<(Resource, f32)>,
}

/// [r14-materials] Where a stage of a site stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteStageState {
    /// Not ordered yet.
    ToOrder,
    /// Ordered; lorries on the way.
    OnTheWay,
    /// All its materials are on site, its work not begun.
    OnSite,
    /// Its work is going on, using up the pile.
    Building,
    /// Done: its materials are in the building.
    Used,
}

impl SiteStageState {
    pub fn label(self) -> &'static str {
        match self {
            SiteStageState::ToOrder => "to order",
            SiteStageState::OnTheWay => "on the way",
            SiteStageState::OnSite => "on site",
            SiteStageState::Building => "being built",
            SiteStageState::Used => "done",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            SiteStageState::ToOrder => "to_order",
            SiteStageState::OnTheWay => "on_the_way",
            SiteStageState::OnSite => "on_site",
            SiteStageState::Building => "building",
            SiteStageState::Used => "done",
        }
    }
}

impl World {
    /// Every ten sim minutes, a sixth of the sites (each its own slot in the
    /// hour, [`site_slot`]): building sites advance, wait for materials at
    /// each quarter, and open when the work is done. [pt-growth] Crews work
    /// the working day only ([`Clock::is_work_hours`], when the cranes
    /// turn), so sites stand still at night; and as each site has its own
    /// minute, the city does not grow a storey all at once.
    pub(super) fn step_construction(&mut self) {
        let slot = (self.clock.tick / 10) % SITE_SLOTS;
        let working = self.clock.is_work_hours();
        // A pure demolition and a site with materials on order still see
        // the hour pass (trucks are ordered round the clock).
        self.step_demolition(slot, working);
        // A site still clearing what stood before waits for the wrecking
        // crew; its materials are ordered when the lot is clear.
        let mut ids: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| b.construction.as_ref().is_some_and(|c| !c.follows_park && !c.held) && b.demolition.is_none() && site_slot(*id) == slot).map(|(id, _)| id).collect();
        // [r19-flags] Flag 28: a dock or station over several lots also
        // waits for the buildings it bought out on the lots round it.
        ids.retain(|&id| !self.site_waits_for_neighbours(id));
        // [r8-parks] A park's other lots keep pace with its lead site.
        self.step_park_followers(slot, working);
        // [r2-traffic] The street networks a truck from out of town can
        // drive (worked out once, only when some site steps now).
        let reach = if ids.is_empty() { None } else { Some(self.supply_networks()) };
        // [r34-builders] Firms from out of town are slower once the town has
        // a trade of its own.
        let local_trade = !ids.is_empty() && self.has_local_trade();
        let tick = self.clock.tick;
        for bid in ids {
            // [r2-traffic] A plot no truck can get to does not build: it
            // says so (K6). Deliveries that found no way wait for
            // `retry_at` and are sent again.
            let builders_ok = reach.as_ref().is_none_or(|r| self.builders_reach(bid, r));
            // [r16-crash] A site finished or cleared by an earlier one in
            // this loop is skipped (was a panic).
            let newly = {
                // [r46-estates] (Nor one that an estate out of money stopped.)
                let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()).filter(|c| !c.held) else { continue };
                let was = c.blocked;
                if !builders_ok {
                    c.blocked = Some(SiteBlock::Builders);
                } else if c.blocked == Some(SiteBlock::Builders) {
                    c.blocked = None;
                }
                (c.blocked.is_some() && c.blocked != was).then_some(c.blocked).flatten()
            };
            if let Some(why) = newly {
                self.site_blocked_alert(bid, why);
            }
            if !builders_ok {
                continue;
            }
            // [r14-builders] The job goes out to tender when the work
            // starts (and again if its contractor went bust).
            if self.needs_tender(bid) {
                self.tender_site(bid);
            }
            // [r19-flagsS] (FL15) Carried up the steps: slower.
            // [r34-builders] And at the pace of the hands at work on it now:
            // a site with no crew on it stands still.
            let pace = self.site_pace_with(bid, local_trade);
            let (order, waiting, before, after) = {
                let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()) else { continue };
                let before = c.progress;
                // One load is kept on the road ahead of the work, so a
                // quarter only stalls when its truck is late.
                let order = !c.ordered && c.deliveries < Construction::DELIVERIES && c.deliveries <= c.stage() + 1 && tick >= c.retry_at;
                if c.waiting_for_materials() || !working {
                    (order, true, before, before)
                } else {
                    let ceiling = (c.stage() as f32 + 1.0) * 0.25;
                    c.progress = (c.progress + c.work_hour_step() * pace).min(ceiling);
                    (order, false, before, c.progress)
                }
            };
            if order {
                self.order_materials(bid);
            } else if self.site_loads_went_missing(bid) {
                // [r25-flags] (PT30-6) Loads booked as on the way that are
                // nowhere (an older game's airport site took its own
                // materials for exports; a lorry lost with a road): the
                // site stood at "on the way" for ever. Ordered again.
                if let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()) {
                    c.due.clear();
                    c.ordered = false;
                }
                self.builders.today.lost_loads += 1;
            }
            if waiting {
                continue;
            }
            if after >= 1.0 {
                self.finish_construction(bid);
            } else if (after * 10.0).floor() > (before * 10.0).floor() {
                self.events.push(SimEvent::BuildingChanged(bid));
            }
        }
    }

    /// [r2-traffic] The street networks (`drive_component`) that reach a
    /// way in from elsewhere (a road off the map, the highway): where a
    /// truck from out of town, or a builder's van, can drive. Empty when
    /// the city has no way in by road at all (then nothing is held back:
    /// a test world, or a city that lives by rail).
    pub(super) fn supply_networks(&self) -> std::collections::HashSet<u32> {
        self.city_leaves().into_iter().filter_map(|n| self.drive_component(n)).collect()
    }

    /// [r2-traffic] Can the builders and their trucks drive to `bid`'s
    /// plot from the city's way in (`supply_networks`)? Homes on a footpath
    /// always can (crews and deliveries come on foot from the nearest
    /// street), as can a building spreading onto the land next door: only
    /// its own plot, the one on the street, is looked at.
    pub(super) fn builders_reach(&self, bid: BuildingId, nets: &std::collections::HashSet<u32>) -> bool {
        if nets.is_empty() {
            return true;
        }
        let Some(b) = self.buildings.get(bid) else { return true };
        let Some(lot) = self.lots.get(b.lot) else { return true };
        let path_home = b.land_use == crate::zoning::LandUse::Residential && !self.roads.try_segment(lot.front_segment).is_some_and(|s| s.is_street());
        if path_home {
            return true;
        }
        // [ferry-islands] On an island with boats to the city: crews and
        // materials come over on the ferry.
        if self.island_supplied(bid) {
            return true;
        }
        // [r19-fix7] A ferry terminal or dock is built from the water: crews
        // and materials come by boat. (A terminal on an island is still a
        // site, so it does not yet link the island: without this it waited
        // for a road forever, and held every other site there with it.)
        if b.port.is_some() {
            return true;
        }
        let by_road = self.truck_stop(bid).and_then(|(seg, _)| self.roads.try_segment(seg).filter(|s| s.alive && s.is_street())).is_some_and(|s| [s.a, s.b].into_iter().any(|n| self.drive_component(n).is_some_and(|c| nets.contains(&c))));
        // [r22-islands] No road, but the shore near: its loads come by
        // works barge (`world/barges.rs`), its crew with them.
        by_road || self.barge_landing(bid).is_some()
    }

    /// [r19-flagsS] (Harvey FL15: "do our build teams bring up supplies on
    /// pathways when there is no road?") A plot with no street to its door,
    /// only a footpath or steps: the lorries stop at the nearest street and
    /// the crew carries everything up by hand (`CARRY_PACE`, and the labour
    /// that costs in `job_estimate`). A plot a car reaches from a side
    /// street is not carried.
    pub fn site_carried(&self, bid: BuildingId) -> bool {
        let Some(l) = self.buildings.get(bid).and_then(|b| self.lots.get(b.lot)) else { return false };
        l.car_segment.is_none() && !self.roads.try_segment(l.front_segment).is_some_and(|s| s.is_street())
    }

    /// [r19-flagsS] For the site card: the street the materials are carried
    /// from, how far and how high.
    pub fn carried_site(&self, bid: BuildingId) -> Option<CarriedSite> {
        if !self.site_carried(bid) {
            return None;
        }
        let l = self.building_lot(bid)?;
        let door = l.entrance();
        let (sid, _, p) = self.roads.nearest_street(door)?;
        let street = self.streets.of(sid).map_or_else(|| "the nearest street".to_string(), |s| s.name.clone());
        Some(CarriedSite { street, metres: p.distance(door), climb_m: (self.ground_height(l.center) - self.ground_height(p)).max(0.0) })
    }

    /// [r19-qa2] Whether builders' trucks can drive to `bid`'s plot now
    /// from the city's way in (what holds a site "builders can't reach").
    pub fn builders_can_reach(&self, bid: BuildingId) -> bool {
        self.builders_reach(bid, &self.supply_networks())
    }

    /// [QA11] (r19-fix5) Can builders' trucks drive to street `seg` from
    /// the city's ways in, or is it on an island the ferries supply? For
    /// the Build tool's verdict on a station fronting that street. True
    /// when the city has no way in by road (nothing to measure against).
    pub fn builders_reach_street(&self, seg: SegmentId) -> bool {
        let nets = self.supply_networks();
        if nets.is_empty() {
            return true;
        }
        let Some(s) = self.roads.try_segment(seg).filter(|s| s.alive) else { return false };
        let comps: Vec<u32> = [s.a, s.b].into_iter().filter_map(|n| self.drive_component(n)).collect();
        if comps.iter().any(|c| nets.contains(c)) {
            return true;
        }
        let islands = &self.connectivity;
        self.lots.iter().any(|(lid, l)| islands.island_lots.get(&lid).is_some_and(|&k| islands.islands.get(k).is_some_and(|i| !i.mainland.is_empty())) && self.drive_component(l.access_node).is_some_and(|c| comps.contains(&c)))
    }

    /// [r2-traffic] Building sites held up because no truck can get to
    /// them: the site, its plot's centre and why (for the marks on the map).
    pub fn blocked_sites(&self) -> Vec<(BuildingId, Vec2, SiteBlock)> {
        self.buildings
            .iter()
            .filter(|(_, b)| b.demolition.is_none())
            .filter_map(|(id, b)| Some((id, self.lots.get(b.lot)?.center, b.construction.as_ref()?.blocked?)))
            .collect()
    }

    /// [r2-traffic] Tell the player once a site is held up: an alert (a
    /// toast; the inspector and the map say so while it lasts).
    pub(super) fn site_blocked_alert(&mut self, bid: BuildingId, why: SiteBlock) {
        let Some(b) = self.buildings.get(bid) else { return };
        let pos = self.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center);
        let text = format!("{}: {} (the building site waits)", b.name, why.text());
        let tick = self.clock.tick;
        self.connectivity.push_alert(tick, crate::world::connectivity::AlertKind::SiteBlocked, pos, Some(bid), 1, text);
    }

    /// [r14-materials] What decides how `bid` is built (its build type).
    pub fn site_facts(&self, bid: BuildingId) -> Option<crate::catalogue::SiteFacts> {
        let b = self.buildings.get(bid)?;
        Some(crate::catalogue::SiteFacts {
            land_use: b.land_use,
            tier: b.tier,
            floors: b.floors,
            business: b.business().map(|z| z.kind),
            look: b.look,
            plant: b.plant.is_some() || b.battery.is_some(),
            infrastructure: b.rail.is_some() || b.port.is_some() || b.depot || b.metro || b.cable || b.service.is_some() || b.is_parking(),
            boxes: self.containers.homes.contains_key(&bid),
            megastructure: b.plot.megablock.is_some() || b.plot.tower.is_some() || b.annex.is_some(),
        })
    }

    /// [r14-materials] How `bid` is (being) built.
    pub fn build_type(&self, bid: BuildingId) -> Option<crate::catalogue::BuildType> {
        self.site_facts(bid).map(|f| crate::catalogue::build_type(&f))
    }

    /// [r14-materials] The bill of materials for building `bid`: every
    /// stage's lines, by its build type, floors, lot and tier
    /// (`crate::catalogue::site_bill`). A plain list of (good, quantity,
    /// stage); builder companies and the hardware store can buy from it.
    pub fn site_bill(&self, bid: BuildingId) -> Vec<crate::catalogue::BillLine> {
        let Some(build) = self.build_type(bid) else { return Vec::new() };
        let Some(b) = self.buildings.get(bid) else { return Vec::new() };
        // [r46-estates] An estate's block goes by what it covers, not by its
        // share of the garden.
        let area = match b.plot.form {
            Some(crate::estate::Form::EstateBlock) => b.ground_m2() / crate::posts::BUILT_COVER,
            _ => self.lots.get(b.lot).map_or(crate::catalogue::MIX_LOT_AREA, |l| l.area()),
        };
        crate::catalogue::site_bill(build, b.floors, area, b.tier)
    }

    /// [r14-materials] The lines of the stage `bid` is being supplied for
    /// (its next delivery) still to order: the stage's bill less what has
    /// come and what is on the road.
    pub fn site_lines_to_order(&self, bid: BuildingId) -> Vec<crate::catalogue::BillLine> {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return Vec::new() };
        let q = c.deliveries.min(Construction::DELIVERIES - 1);
        let stage = crate::catalogue::Stage::of_quarter(q);
        let bill = self.site_bill(bid);
        crate::catalogue::stage_lines(&bill, stage)
            .filter_map(|l| {
                let had: f32 = c.delivered.iter().chain(c.due.iter()).filter(|d| d.stage == q && d.good == l.good).map(|d| d.qty).sum();
                let left = l.qty - had;
                (left > 0.05).then_some(crate::catalogue::BillLine { qty: left, ..*l })
            })
            .collect()
    }

    /// [r14-materials] Materials for a building site's next stage, by its
    /// bill of materials (`site_bill`). [r14-builders] Bought by the site's
    /// builder line by line (`World::buy_site_load`, `world/builders.rs`):
    /// from its yard, a scrap yard, the builders' merchant or a maker in
    /// town, else imported (all of a stage's imports on one lorry).
    pub(super) fn order_materials(&mut self, bid: BuildingId) {
        if self.buildings.get(bid).and_then(|b| b.construction.as_ref()).is_none() {
            return;
        }
        self.buy_site_load(bid);
    }

    /// [r25-flags] Is a load for site `bid` somewhere on its way: waiting
    /// for its hour or a driver, on a lorry, on a ferry pier, in a ship's
    /// hold, on (or bound for) a works barge, or on a rail order?
    pub fn site_load_in_transit(&self, bid: BuildingId) -> bool {
        self.freight_queue.iter().any(|q| q.cargo.to == bid)
            || self.traffic.cars.values().any(|c| c.cargo.is_some_and(|k| k.to == bid && k.amount > 0.0))
            || self.ports.ferry_freight.iter().any(|l| l.cargo.to == bid)
            || self.ports.ships.values().any(|s| s.cargo.iter().any(|k| k.to == bid))
            || self.boats.boats.values().filter_map(|b| b.barge.as_ref()).any(|r| r.loads.iter().any(|k| k.to == bid))
            || self.boats.barge_feeders.iter().any(|f| f.site == bid)
            || self.rail.orders.iter().any(|o| o.cargo.to == bid)
    }

    /// [r25-flags] Site `bid` waits for loads (`due`) and none of them is
    /// anywhere on its way.
    pub fn site_loads_went_missing(&self, bid: BuildingId) -> bool {
        self.buildings.get(bid).and_then(|b| b.construction.as_ref()).is_some_and(|c| !c.due.is_empty()) && !self.site_load_in_transit(bid)
    }

    /// [r25-flags] (PT30-6) Where the loads site `bid` waits for are, in
    /// words: "2 loads: 1 waiting for a driver at the yard, 1 on the
    /// road". None when nothing is on its way.
    pub fn site_loads_where(&self, bid: BuildingId) -> Option<String> {
        let tick = self.clock.tick;
        let held = self.freight_queue.iter().filter(|q| q.cargo.to == bid && q.held > 0).count();
        let queued = self.freight_queue.iter().filter(|q| q.cargo.to == bid && q.held == 0).count();
        let next = self.freight_queue.iter().filter(|q| q.cargo.to == bid && q.held == 0).map(|q| q.due).min();
        let feeders = self.boats.barge_feeders.iter().filter(|f| f.site == bid).count();
        let road = self.traffic.cars.values().filter(|c| c.cargo.is_some_and(|k| k.to == bid && k.amount > 0.0)).count().saturating_sub(feeders);
        let pier = self.ports.ferry_freight.iter().filter(|l| l.cargo.to == bid).count();
        let hold: usize = self.ports.ships.values().map(|s| s.cargo.iter().filter(|k| k.to == bid).count()).sum();
        let barge: usize = self.boats.boats.values().filter_map(|b| b.barge.as_ref()).map(|r| r.loads.iter().filter(|k| k.to == bid).count()).sum();
        let rail = self.rail.orders.iter().filter(|o| o.cargo.to == bid).count();
        let total = held + queued + feeders + road + pier + hold + barge + rail;
        if total == 0 {
            return None;
        }
        let mut parts: Vec<String> = Vec::new();
        if queued > 0 {
            let when = next.filter(|&t| t > tick).map_or(String::new(), |t| format!(" (sets off about {:02}:{:02}; lorries keep working hours)", (t / 60) % 24, t % 60));
            parts.push(format!("{queued} waiting to set off{when}"));
        }
        for (n, what) in [(held, "waiting for a driver at the yard"), (road, "on the road"), (feeders, "on the road to the quay for the works barge"), (pier, "at the ferry pier for the next boat"), (hold, "in a ship's hold"), (barge, "on the works barge"), (rail, "waiting for a freight train")] {
            if n > 0 {
                parts.push(format!("{n} {what}"));
            }
        }
        Some(format!("{total} load{}: {}", if total == 1 { "" } else { "s" }, parts.join(", ")))
    }

    /// [r25-flags] (PT30-6, Harvey: "0% built, how can I check its
    /// progress? is it stalled?") What building site `bid` is doing or
    /// waiting for now, for its card and the remote API: a short key
    /// (`building`, `access`, `clearing`, `neighbours`, `park`,
    /// `materials`, `night`) and a sentence naming the stage and, when it
    /// waits, exactly what for. None when it is not a building site.
    pub fn site_holdup(&self, bid: BuildingId) -> Option<(&'static str, String)> {
        let b = self.buildings.get(bid)?;
        let c = b.construction.as_ref()?;
        let stage = crate::catalogue::Stage::ALL.iter().find(|s| s.index() == c.stage()).map_or("work", |s| s.label());
        if b.demolition.is_some() {
            return Some(("clearing", "Waiting for the wrecking crew: what stood here comes down first, then the materials are ordered.".into()));
        }
        // [r46-estates] A block of an estate waiting for its phase, or for
        // its developer's money.
        if c.held {
            return Some(self.housing_holdup(bid));
        }
        if let Some(k) = c.blocked {
            // [r25-flags] (PT30-12) No road, and the barge could not take it.
            if k == SiteBlock::Deliveries && self.site_off_the_roads(bid) && !self.island_supplied(bid) {
                let again = if c.retry_at > self.clock.tick { format!("; it asks again about {:02}:{:02}", (c.retry_at / 60) % 24, c.retry_at % 60) } else { String::new() };
                return Some(match self.barge_refusal(bid) {
                    Some(why) => ("access", format!("Waiting for a works barge (no road reaches the plot): {why}{again}.")),
                    None => ("materials", format!("Waiting for a works barge (no road reaches the plot): one will take its loads at the next order{again}.")),
                });
            }
            let then = if k == SiteBlock::Deliveries && c.retry_at > self.clock.tick { format!(" (the lorry tries again about {:02}:{:02})", (c.retry_at / 60) % 24, c.retry_at % 60) } else { String::new() };
            return Some(("access", format!("Waiting for access: {}{then}. A street joined to the city's roads up to the plot (or a quay or shore within {:.0} m for a works barge) gets it going.", k.text(), super::barges::ASHORE_MAX)));
        }
        if self.site_waits_for_neighbours(bid) {
            return Some(("neighbours", "Waiting for the ground: a building the city bought out for it is still coming down next door.".into()));
        }
        if c.follows_park {
            return Some(("park", "Part of a park built as one project: it keeps pace with the park's main site and opens with it.".into()));
        }
        if c.waiting_for_materials() {
            let wants = crate::catalogue::describe_load(&self.site_materials(bid).iter().find(|s| s.stage.index() == c.deliveries.min(Construction::DELIVERIES - 1)).map(|s| if s.due.is_empty() { s.bill.clone() } else { s.due.clone() }).unwrap_or_default());
            let text = match self.site_loads_where(bid) {
                Some(w) => format!("Waiting for materials for the {stage} ({wants}). {w}."),
                None if !c.due.is_empty() => format!("Waiting for materials for the {stage} ({wants}): the loads went missing on the way and are being ordered again within the hour."),
                None if c.retry_at > self.clock.tick => format!("Waiting for materials for the {stage} ({wants}): ordered again about {:02}:{:02}.", (c.retry_at / 60) % 24, c.retry_at % 60),
                None => format!("Waiting for materials for the {stage} ({wants}): being ordered within the hour."),
            };
            return Some(("materials", text));
        }
        if !self.clock.is_work_hours() {
            return Some(("night", format!("The {stage} is under way; the crew is off until 08:00 (sites work 08:00-17:00).")));
        }
        // [r34-builders] The hands at work on it set its pace.
        let hands = self.site_hands(bid);
        if hands == 0 {
            let crew = self.site_crew(bid);
            return Some(("crew", if crew.is_empty() { format!("The {stage} stands still: the builder has no crew free for it (one crew a site); it waits for one, or goes back to tender.") } else { format!("The {stage} stands still until its crew ({} of them) gets here.", crew.len()) }));
        }
        Some(("building", format!("The crew is at work on the {stage}: {hands} at work, {:.0}% of a full crew's pace.", self.site_pace(bid) * 100.0)))
    }

    /// [r14-materials] A building site's materials stage by stage: the
    /// bill, what has come, what is on the road, what is left in the pile,
    /// and where the stage stands. For the inspector and the remote API.
    pub fn site_materials(&self, bid: BuildingId) -> Vec<SiteStage> {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return Vec::new() };
        let bill = self.site_bill(bid);
        let pile = c.on_site();
        let sum = |v: &[SiteLoad], q: u8| -> Vec<(Resource, f32)> {
            let mut out: Vec<(Resource, f32)> = Vec::new();
            for l in v.iter().filter(|l| l.stage == q) {
                match out.iter_mut().find(|(r, _)| *r == l.good) {
                    Some(e) => e.1 += l.qty,
                    None => out.push((l.good, l.qty)),
                }
            }
            out
        };
        crate::catalogue::Stage::ALL
            .iter()
            .map(|&stage| {
                let q = stage.index();
                let state = if c.stage() > q || c.progress >= 1.0 {
                    SiteStageState::Used
                } else if c.deliveries > q {
                    if c.stage() == q { SiteStageState::Building } else { SiteStageState::OnSite }
                } else if c.deliveries == q && (c.ordered || !c.due.is_empty()) {
                    SiteStageState::OnTheWay
                } else {
                    SiteStageState::ToOrder
                };
                SiteStage {
                    stage,
                    state,
                    bill: crate::catalogue::stage_lines(&bill, stage).map(|l| (l.good, l.qty)).collect(),
                    delivered: sum(&c.delivered, q),
                    due: sum(&c.due, q),
                    on_site: sum(&pile, q),
                }
            })
            .collect()
    }

    /// [r14-materials] The goods in a building site's stockpile now, the
    /// biggest pile (by weight of units) first: what its stacks are drawn as.
    pub fn site_pile_goods(&self, bid: BuildingId) -> Vec<Resource> {
        let Some(c) = self.buildings.get(bid).and_then(|b| b.construction.as_ref()) else { return Vec::new() };
        let mut v: Vec<(Resource, f32)> = Vec::new();
        for l in c.on_site() {
            match v.iter_mut().find(|(r, _)| *r == l.good) {
                Some(e) => e.1 += l.qty,
                None => v.push((l.good, l.qty)),
            }
        }
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v.into_iter().map(|(r, _)| r).collect()
    }

    /// [r14-materials] What a lorry load is: for a building site, every
    /// material of the stage riding in it; else the one good.
    pub fn load_manifest(&self, cargo: &crate::traffic::Cargo) -> Vec<(Resource, f32)> {
        let riding: Vec<(Resource, f32)> = self
            .buildings
            .get(cargo.to)
            .and_then(|b| b.construction.as_ref())
            .map(|c| c.due.iter().filter(|d| d.via == cargo.resource).map(|d| (d.good, d.qty)).collect())
            .unwrap_or_default();
        if riding.is_empty() {
            vec![(cargo.resource, cargo.amount)]
        } else {
            riding
        }
    }

    /// [r14-materials] A load reached building site `bid` (booked as
    /// `via`): its lines go onto the stockpile, and when the stage's whole
    /// bill is on site the stage is supplied and its work can go on. A load
    /// the site was not waiting for (an older save's parts) counts as the
    /// stage's delivery, as loads always did.
    pub(super) fn site_received(&mut self, bid: BuildingId, via: Resource, amount: f32) {
        let complete = {
            let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()) else { return };
            let q = c.deliveries.min(Construction::DELIVERIES - 1);
            let mut came: Vec<SiteLoad> = Vec::new();
            c.due.retain(|d| {
                if d.via == via {
                    came.push(*d);
                    false
                } else {
                    true
                }
            });
            if came.is_empty() {
                c.delivered.push(SiteLoad { good: via, qty: amount, stage: q, via });
                true
            } else {
                c.delivered.extend(came);
                false
            }
        };
        let complete = complete || self.site_lines_to_order(bid).is_empty();
        let Some(c) = self.buildings.get_mut(bid).and_then(|b| b.construction.as_mut()) else { return };
        if complete && c.due.is_empty() {
            c.deliveries = c.deliveries.saturating_add(1);
            c.ordered = false;
            // The stage's pile is drawn on the site.
            self.events.push(SimEvent::BuildingChanged(bid));
        } else if c.due.is_empty() {
            // Something went missing on the way (`site_unsupplied`): order
            // the rest again.
            c.ordered = false;
        }
    }

    /// Open a finished building: the real homes and jobs appear, the site
    /// crew is let go (and steps outside if it was on site). Public so tests
    /// and scripts can skip the wait.
    pub fn finish_construction(&mut self, bid: BuildingId) {
        // Whatever stood there comes down first.
        if self.buildings.get(bid).is_some_and(|b| b.demolition.is_some()) {
            self.finish_demolition(bid);
        }
        self.count_mall_bays(bid);
        let tick = self.clock.tick;
        let car_access = self.buildings.get(bid).and_then(|b| self.lots.get(b.lot)).is_none_or(|l| l.car_access());
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let Some(site) = b.construction.take() else { return };
        // [r8-parks] A park opens as one: its lead site opening opens the
        // park's other lots with it.
        let park_lead = b.land_use == LandUse::Park && !site.follows_park;
        let park_lot = b.lot;
        let crew = std::mem::take(&mut b.workers);
        self.measure_ground(bid);
        let b = &mut self.buildings[bid];
        b.recompute_capacity();
        if !car_access {
            b.parking_capacity = 0;
        }
        b.built_tick = tick;
        let name = b.name.clone();
        // [r19-civic] A city structure opens with the staff and car park it
        // was placed with.
        if let Some(plan) = site.civic {
            self.civic_site_opened(bid, plan, car_access);
        }
        // [r14-builders] The builder's books, and its crew step out.
        self.site_finished(bid, &site);
        for cid in crew {
            if self.citizens.get(cid).is_some_and(|c| c.work == Some(bid)) {
                self.lay_off(cid, Some(format!("Topped out {name}. Crew's laid off; looking for the next site.")));
            }
            self.step_out(cid, bid);
        }
        // [K34] A stack developer's home is built from its boxes.
        self.box_home_finished(bid);
        self.events.push(SimEvent::BuildingChanged(bid));
        // [land] The buyer moves in; a mansion starts its NIMBY pull.
        self.estate_finished(bid);
        // [r46-estates] Those who bought off the plan get their keys.
        self.housing_block_opens(bid);
        // [tenants] Cut into units to let, if it can be.
        self.plan_units(bid, false);
        // [megablocks] An arcology opens, its corp's own shops with it.
        self.megablock_opened(bid);
        // [relocate] A business that moved here takes its old staff back.
        self.rehire_moved_staff(bid);
        self.building_opened(bid);
        if self.buildings.get(bid).is_some_and(|b| b.land_use == LandUse::Park) {
            // [r8-parks] Its car park's bays, and the rest of the park.
            self.sync_park_bays();
            if park_lead {
                for f in self.park_sites(park_lot, true) {
                    self.finish_construction(f);
                }
            }
        }
    }

    /// [under-construction] `bid` has just opened (topped out, or its lot
    /// cleared): the lists that only list working buildings take it in now
    /// rather than at their next refresh.
    fn building_opened(&mut self, bid: BuildingId) {
        let Some(b) = self.buildings.get(bid).filter(|b| b.operating()) else { return };
        let (rail, power, port) = (b.rail.is_some() || b.metro, b.is_power(), b.port.is_some());
        self.refresh_closed_grounds();
        // [r19-flags] A dock cleared and open: its ships and ferries start.
        if port {
            self.refresh_port_links();
        }
        if rail {
            self.refresh_facility_cache();
        }
        if power {
            self.refresh_power();
        }
    }
}

impl World {
    /// Every sim hour: wrecking crews take buildings down from the top,
    /// rubble trucks leave as the debris piles up, and finished sites hand
    /// the lot over (vacant, or to the building waiting for it).
    /// [pt-growth] In the site's own slot of the hour, and in working hours
    /// only, as the builders.
    pub(super) fn step_demolition(&mut self, slot: u64, working: bool) {
        if !working {
            return;
        }
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(id, b)| b.demolition.is_some() && site_slot(*id) == slot).map(|(id, _)| id).collect();
        for bid in ids {
            let (before, after, haul) = {
                // [r16-crash] Gone or finished since the list was made: skipped.
                let Some(d) = self.buildings.get_mut(bid).and_then(|b| b.demolition.as_mut()) else { continue };
                let before = d.progress;
                d.progress = (d.progress + d.work_hour_step()).min(1.0);
                let haul = d.loads < d.loads_due();
                if haul {
                    d.loads += 1;
                }
                (before, d.progress, haul)
            };
            if haul {
                self.haul_rubble(bid);
            }
            if after >= 1.0 {
                self.finish_demolition(bid);
            } else if (after * 10.0).floor() > (before * 10.0).floor() {
                self.events.push(SimEvent::BuildingChanged(bid));
            }
        }
    }

    /// [pt-growth] Say why `bid` is coming down, if it is and nobody said.
    pub(super) fn tag_demolition(&mut self, bid: BuildingId, reason: crate::buildings::DemolitionReason) {
        if let Some(d) = self.buildings.get_mut(bid).and_then(|b| b.demolition.as_mut()) {
            if d.reason == crate::buildings::DemolitionReason::Unknown {
                d.reason = reason;
            }
        }
    }

    /// A dump truck of rubble leaves the site: to the nearest freight yard
    /// when the city has one (the rubble goes out by rail), else off the
    /// edge of the map. The site does not wait for it.
    fn haul_rubble(&mut self, bid: BuildingId) {
        let amount = 6.0 + self.buildings.get(bid).and_then(|b| b.demolition.as_ref()).map_or(0.0, |d| d.floors as f32 * 2.0);
        if let Some(yard) = self.nearest_yard(bid) {
            // Nothing is sold and nothing stocked: the yard takes it off the
            // developer's hands.
            let cargo = Cargo { from: bid, to: yard, resource: crate::catalogue::RUBBLE, amount: 0.0, price: 0.0 };
            self.dispatch_truck(TruckOrigin::Building(bid), cargo, RUBBLE_TRUCK_COLOR);
            return;
        }
        if self.truck_count() >= self.truck_cap() {
            return;
        }
        let route = (|| {
            let (from_seg, from_pt) = self.truck_stop(bid)?;
            // The road out of town furthest from the centre, among those
            // the site's own street reaches.
            let comp = self.road_component(self.roads.segment(from_seg).a);
            let entry = self.city_leaves().into_iter().filter(|&n| self.road_component(n) == comp).max_by(|a, b| self.roads.node(*a).pos.length().total_cmp(&self.roads.node(*b).pos.length()))?;
            let node = self.roads.node(entry);
            let seg = *node.segments.iter().find(|&&s| self.roads.segment(s).alive)?;
            self.traffic.net.find_route(from_seg, from_pt, seg, node.pos)
        })();
        if let Some((route, s0, s1)) = route {
            // Bound out of town: a null buyer, so arriving delivers nothing.
            let cargo = Cargo { from: bid, to: BuildingId::default(), resource: crate::catalogue::RUBBLE, amount, price: 0.0 };
            self.traffic.spawn_car(CitizenId::default(), Some(cargo), route, s0, s1, RUBBLE_TRUCK_COLOR);
        }
    }

    /// The last of the rubble is gone. A building that was only coming
    /// down is removed and its lot left vacant (a lot made for the site
    /// goes with it); one being replaced moves on to building its
    /// successor, and a civic structure that took the lot over appears.
    /// Public so tests and scripts can skip the wait.
    pub fn finish_demolition(&mut self, bid: BuildingId) {
        let tick = self.clock.tick;
        // [r11-lot-memory] The lot remembers what stood.
        if let Some(d) = self.buildings.get(bid).and_then(|b| b.demolition.clone()) {
            self.remember_demolished(bid, Some(&d));
        }
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let Some(d) = b.demolition.take() else { return };
        if !d.clear_lot {
            if let Some(c) = b.construction.as_mut() {
                // Loads that turned up for the old building are not parts.
                c.deliveries = 0;
                c.ordered = false;
                c.due.clear();
                c.delivered.clear();
            }
            let site = b.construction.is_some();
            if site {
                // From wrecking crew to building crew.
                b.recompute_capacity();
                b.built_tick = tick;
            }
            self.events.push(SimEvent::BuildingChanged(bid));
            if site {
                self.order_materials(bid);
            } else {
                self.building_opened(bid);
            }
            return;
        }
        let lot = b.lot;
        let name = b.name.clone();
        let crew = std::mem::take(&mut b.workers);
        for cid in crew {
            if self.citizens.get(cid).is_some_and(|c| c.work == Some(bid)) {
                self.lay_off(cid, Some(format!("{name} is down and carted off. Crew's laid off; looking for the next job.")));
            }
        }
        self.step_outside(bid, self.lots.get(lot).filter(|l| l.building == Some(bid)).map(|l| l.entrance()));
        let plot = self.buildings.remove(bid).map(|b| b.plot).unwrap_or_default();
        if self.lots.get(lot).is_some_and(|l| l.building == Some(bid)) {
            self.lots[lot].building = None;
            let made_for_site = d.own_lot
                && !self.zones.contains_key(self.lots[lot].zone)
                && !self.facilities.values().any(|f| f.lot == Some(lot))
                && !self.ports.ports.values().any(|p| p.lot == Some(lot));
            if made_for_site {
                self.lots.remove(lot);
                self.rebuild_walk();
                self.events.push(SimEvent::LotsChanged);
            }
        }
        self.events.push(SimEvent::BuildingRemoved(bid, lot));
        // [land] Its extra plots are free; a plot someone bought joins them.
        self.estate_building_gone(bid, &plot, lot);
    }

    /// Called by `demolish_with`: turn the building into a demolition site
    /// instead of removing it. False when it should go at once: civic
    /// structures and car parks (they appear at once too), sites still at
    /// groundworks, and buildings whose ground is gone under a road or
    /// another building.
    pub(super) fn begin_demolition(&mut self, bid: BuildingId, at: Option<Vec2>, memory: Option<&str>) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        if Self::is_civic_structure(b) || b.is_parking() {
            return false;
        }
        let already = b.demolition.is_some();
        if !already && b.construction.as_ref().is_some_and(|c| c.progress < GROUNDWORKS) {
            return false;
        }
        // The parcel to fence off: its own, or after a rebuild whatever
        // parcel now covers the spot it stood on.
        let (lot, own_lot) = match at {
            None if self.lots.get(b.lot).is_some_and(|l| l.building == Some(bid)) => (b.lot, b.demolition.as_ref().is_some_and(|d| d.own_lot)),
            None => return false,
            Some(p) => match self.demolition_lot(bid, p) {
                Some(found) => found,
                None => return false,
            },
        };
        if !already {
            self.empty_building(bid, memory.map(str::to_string), at);
        }
        let b = &mut self.buildings[bid];
        let mut d = match b.demolition.take() {
            Some(d) => d,
            None => {
                let mut d = Demolition::of(b, true);
                if let Some(c) = &b.construction {
                    // A site part-built: only what stands comes down.
                    let built = ((c.progress - GROUNDWORKS) / 0.84).clamp(0.0, 1.0);
                    d.floors = ((b.floors as f32 * built).round() as u8).max(1);
                    d.days = Demolition::days_for(d.floors);
                }
                d
            }
        };
        // A redevelopment interrupted half way: nothing follows any more.
        d.clear_lot = true;
        d.own_lot = own_lot;
        b.demolition = Some(d);
        // The placeholder keeps it out of every home, job, shop and market
        // search, exactly as a building site is.
        if b.construction.is_none() {
            b.construction = Some(Construction::new(1.0));
        }
        b.put_business(None);
        b.high_land_days = 0;
        b.lot = lot;
        b.recompute_capacity();
        self.lots[lot].building = Some(bid);
        self.events.push(SimEvent::BuildingChanged(bid));
        true
    }

    /// Where a demolition site stands after a rebuild: the parcel that now
    /// covers the spot when it is free, or a parcel made for the purpose
    /// when the zone was erased. `None` (clear it at once) when another
    /// building holds the spot or a road runs over it; a demolition site
    /// already there takes on this one's rubble.
    fn demolition_lot(&mut self, bid: BuildingId, at: Vec2) -> Option<(LotId, bool)> {
        let hit = self.lots.iter().find(|(_, l)| l.contains(at)).map(|(id, l)| (id, l.building));
        match hit {
            Some((id, None)) => Some((id, false)),
            Some((id, Some(other))) if other == bid => Some((id, false)),
            Some((_, Some(other))) => {
                let floors = self.buildings.get(bid).map_or(1, |b| b.demolition.as_ref().map_or(b.floors, |d| d.floors));
                if let Some(d) = self.buildings.get_mut(other).and_then(|o| o.demolition.as_mut()) {
                    d.floors = d.floors.max(floors);
                    d.days = d.days.max(Demolition::days_for(d.floors));
                }
                None
            }
            None => {
                let lu = self.buildings.get(bid).map_or(LandUse::Residential, |b| b.demolition.as_ref().map_or(b.land_use, |d| d.land_use));
                let lot = self.rubble_lot(at, lu)?;
                Some((self.lots.insert(lot), true))
            }
        }
    }

    /// A parcel of the usual size for `lu`, centred where a building stood,
    /// facing the nearest street or path. `None` when a road now runs
    /// through the spot.
    fn rubble_lot(&self, at: Vec2, lu: LandUse) -> Option<Lot> {
        let (sid, t, q) = self.roads.nearest_on_network(at)?;
        let clearance = q.distance(at) - self.roads.segment(sid).half_width() - crate::zoning::SIDEWALK;
        if clearance < 4.0 {
            return None;
        }
        let front_dir = (q - at).normalize_or_zero();
        if front_dir == Vec2::ZERO {
            return None;
        }
        let (hw, hd) = (lu.lot_width() * 0.5, (lu.lot_depth() * 0.5).min(clearance));
        let inward = -front_dir;
        let along = Vec2::new(inward.y, -inward.x);
        let corners = [at - along * hw - inward * hd, at + along * hw - inward * hd, at + along * hw + inward * hd, at - along * hw + inward * hd];
        let entrance = corners[0].lerp(corners[1], 0.5);
        let (car_segment, car_point) = if self.roads.segment(sid).is_street() {
            (Some(sid), entrance)
        } else {
            match self.roads.nearest_street(entrance) {
                Some((cs, _, cq)) if cq.distance(entrance) < 260.0 => (Some(cs), self.roads.curb_toward(cs, cq, entrance)),
                _ => (None, entrance),
            }
        };
        Some(Lot {
            zone: ZoneId::default(),
            land_use: lu,
            polygon: corners.to_vec(),
            corners,
            front_edge: [corners[0], corners[1]],
            center: at,
            front_dir,
            front_segment: sid,
            front_t: t,
            access_node: self.roads.nearest_endpoint(sid, t),
            building: None,
            landlocked: false,
            footfall_today: 0,
            footfall_hour: 0,
            car_segment,
            car_point,
            park: None,
            shore: Default::default(),
        })
    }

    /// [r32-econ] The one way to empty a building that is coming down or
    /// being rebuilt: tenants leave, households lose their home (with
    /// `memory`, or a plain note), staff are laid off, anyone inside steps
    /// out. The building itself stays (`remove_building` takes it away).
    pub(in crate::world) fn empty_building(&mut self, bid: BuildingId, memory: Option<String>, at: Option<Vec2>) {
        // [tenants] The businesses renting units leave with everyone else.
        if self.buildings.get(bid).is_some_and(|b| !b.units.is_empty()) {
            self.evict_tenants(bid, "its building coming down");
        }
        let tick = self.clock.tick;
        let Some(b) = self.buildings.get_mut(bid) else { return };
        let residents = std::mem::take(&mut b.residents);
        let households = std::mem::take(&mut b.households);
        let workers = std::mem::take(&mut b.workers);
        b.clear_visitors();
        let name = b.name.clone();
        let lot = b.lot;
        let note = memory.unwrap_or_else(|| format!("{name} was demolished. Homeless again."));
        for cid in residents {
            if let Some(c) = self.citizens.get_mut(cid) {
                if c.home == Some(bid) {
                    c.home = None;
                    c.remember(tick, note.clone());
                    self.concerns.heard(cid, c, crate::concerns::Concern::Displacement, 0.8);
                    self.economy.displaced_total += 1;
                }
            }
        }
        for hid in households {
            if let Some(h) = self.households.get_mut(hid) {
                if h.home == Some(bid) {
                    h.home = None;
                    h.notice = None;
                    // [r42-hkbugs] (B13) They look for a home at once
                    // (`rehouse_displaced`), not at midnight.
                    self.society.homeless.displaced.push(hid);
                }
            }
        }
        for cid in workers {
            if self.citizens.get(cid).is_some_and(|c| c.work == Some(bid)) {
                self.lay_off(cid, None);
            }
        }
        let out = self.lots.get(lot).filter(|l| l.building == Some(bid)).map(|l| l.entrance()).or(at).unwrap_or(Vec2::ZERO);
        self.step_outside(bid, Some(out));
    }

    /// [r46-estates] Whoever is inside `bid` is out before its `door` (None:
    /// where they were), each on a place of their own, and thinks about what
    /// to do next. (All of them were set down on one point: with the clock
    /// stopped, as it is while a player pulls a street down, thirty people
    /// stood inside each other at every front door.)
    fn step_outside(&mut self, bid: BuildingId, door: Option<Vec2>) {
        let ids: Vec<CitizenId> = self.citizens.iter().filter(|(_, c)| c.inside == Some(bid)).map(|(id, _)| id).collect();
        let mut places = door.map(|p| self.places_outside(p, ids.len())).unwrap_or_default().into_iter();
        for id in ids {
            let c = &mut self.citizens[id];
            c.inside = None;
            c.activity = Activity::Idle;
            c.next_decision_tick = self.clock.tick + 1;
            if let Some(p) = places.next() {
                (c.pos, c.prev_pos) = (p, p);
            }
        }
    }

    /// [r32-econ] The one way a building leaves the world: its record goes,
    /// the lot it stood on (`lot`, while that still names it) is free, the
    /// `BuildingRemoved` event names `lot`, and its extra plots, owner
    /// records and any plot someone bought for it are released
    /// (`estate_building_gone`). Whoever was in it is the caller's
    /// business (`empty_building`). Returns the building taken away.
    pub(in crate::world) fn remove_building(&mut self, bid: BuildingId, lot: LotId) -> Option<Building> {
        let b = self.buildings.remove(bid)?;
        if self.lots.get(lot).is_some_and(|l| l.building == Some(bid)) {
            self.lots[lot].building = None;
        }
        self.events.push(SimEvent::BuildingRemoved(bid, lot));
        self.estate_building_gone(bid, &b.plot, lot);
        Some(b)
    }

    /// Tear a building down and put up its successor on the same lot: the
    /// tenants and staff leave now, the wrecking crew clears the old
    /// building, then the new one (at `tier`, `floors` high) is built.
    pub(super) fn redevelop(&mut self, bid: BuildingId, tier: Tier, floors: u8, value: f32) {
        let Some(b) = self.buildings.get(bid) else { return };
        let memory = format!("{} was torn down and rebuilt for richer tenants. The rent went up with it.", b.name);
        self.redevelop_with(bid, tier, floors, value, memory, false);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::Redevelopment);
    }

    /// [land] `redevelop` with the residents' `memory` given, and for a
    /// firm rebuilding bigger, `keep_business` (no change of trade).
    pub(super) fn redevelop_with(&mut self, bid: BuildingId, tier: Tier, floors: u8, value: f32, memory: String, keep_business: bool) {
        let Some(b) = self.buildings.get(bid) else { return };
        // [r25-stories] [r25-empireind] No heavy works is rebuilt where the
        // story bars it (the Empire District): one rebuilt there comes back as
        // shops (its business, if any, replaced by a commercial one below).
        // A firm keeping its trade (`keep_business`: growing, a mall) is
        // refused before it gets here (`works_barred`); should one slip
        // through, nothing happens.
        let convert = self.works_barred(bid);
        if convert && keep_business {
            return;
        }
        // A site already coming down keeps its demolition; a site still
        // being built has only a storey to clear.
        let old = match (&b.construction, &b.demolition) {
            (_, Some(d)) => d.clone(),
            (Some(_), None) => {
                let mut d = Demolition::of(b, false);
                d.floors = 1;
                d.days = Demolition::days_for(1);
                d
            }
            (None, None) => Demolition::of(b, false),
        };
        // [r4-decks] Rebuilt under a raised road: no taller than its deck
        // allows over any of its plots.
        let floors = match self.deck_cap_plots(&std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).collect::<Vec<_>>()) {
            Some(cap) => floors.min(cap.max(1)),
            None => floors,
        };
        let prime = !self.slum_look_allowed(b.lot, b.look, value);
        self.empty_building(bid, Some(memory), None);
        let seed = self.fresh_seed();
        let tick = self.clock.tick;
        let b = &mut self.buildings[bid];
        if convert {
            b.land_use = LandUse::Commercial;
        }
        b.high_land_days = 0;
        b.notice_until = None;
        // [r25-tall] Any offer is done with; a rebuild on dear land is
        // never in a bottom-tier style.
        b.redev_offer = None;
        b.prime_site = prime;
        // [r25-dense] ... and no bottom-tier style off a low-density block
        // (outside the Walled Quarter and the Shantytown).
        b.split = 0;
        b.rooftop = 0;
        // [r42-density] What opens here fills its own floors from scratch.
        b.post_m2 = 0.0;
        b.tier = tier;
        b.floors = floors.max(1);
        b.condition = 1.0;
        b.built_tick = tick;
        b.seed = seed;
        b.demolition = Some(old);
        b.construction = Some(Construction::new(Construction::days_for(b.floors, tier)));
        // [r18-jobs] Any extension under way goes with the old building.
        b.extension = None;
        b.recompute_capacity();
        b.update_rent(value);
        // The business that reopens in it: the same one only if it paid its
        // way (decided now, as the old one closes for the works).
        if convert {
            self.reopen_converted_works(bid);
        } else if !keep_business {
            self.reopen_after_rebuild(bid);
        }
        self.events.push(SimEvent::BuildingChanged(bid));
    }

    /// [r25-stories] A works rebuilt as shops where no industry may go up:
    /// its old business (any, open or shut) closes (`set_business` winds up
    /// its till) and the shop the market wants opens in its place.
    fn reopen_converted_works(&mut self, bid: BuildingId) {
        let Some(b) = self.buildings.get(bid) else { return };
        if b.business().is_none() {
            return;
        }
        let jobs = b.planned_capacity().1;
        let menu = self.commercial_sub_set(b.lot).map(|s| s.menu());
        let kind = match menu {
            Some(m) => self.pick_business_kind_from(m, jobs),
            None => self.pick_business_kind(LandUse::Commercial, jobs),
        };
        self.set_business(bid, kind.map(|k| crate::market::Business::new(k, jobs)));
        self.fit_business_name(bid);
    }

    /// [r19-flags] A city dock or station site whose ground still has a
    /// building it bought out coming down on a lot of its own (one only
    /// partly under the footprint): it waits, as for its own clearing.
    pub(super) fn site_waits_for_neighbours(&self, id: BuildingId) -> bool {
        let Some(b) = self.buildings.get(id) else { return false };
        if !b.construction.as_ref().is_some_and(|c| c.civic.is_some()) || (b.port.is_none() && b.rail.is_none() && b.airport.is_none() && !b.cable) {
            return false;
        }
        let Some(fp) = self.lots.get(b.lot).map(|l| l.polygon.clone()) else { return false };
        self.buildings_under(&fp).into_iter().any(|(other, _)| other != id && self.buildings.get(other).is_some_and(|o| o.demolition.as_ref().is_some_and(|d| d.reason == crate::buildings::DemolitionReason::CityTakeover)))
    }

    /// A civic structure is being set down on `lot_id`. If a demolition site
    /// stands there (the take-over just started it), the structure inherits
    /// the clearing: the site building goes, the structure works from the
    /// start, and its lot shows the demolition until the rubble is gone.
    pub(super) fn take_clearing(&mut self, lot_id: LotId) -> Option<Demolition> {
        let old = self.lots.get(lot_id)?.building?;
        let mut d = self.buildings.get(old)?.demolition.clone()?;
        // The wrecking crew goes with the site; the structure hires its own.
        let crew = std::mem::take(&mut self.buildings[old].workers);
        for cid in crew {
            if self.citizens.get(cid).is_some_and(|c| c.work == Some(old)) {
                self.lay_off(cid, None);
            }
        }
        let (plot, primary) = self.buildings.remove(old).map(|b| (b.plot, b.lot)).unwrap_or_default();
        self.lots[lot_id].building = None;
        if self.lots.get(primary).is_some_and(|l| l.building == Some(old)) {
            self.lots[primary].building = None;
        }
        self.events.push(SimEvent::BuildingRemoved(old, lot_id));
        // [review] The structure takes this plot whoever had bought it; the
        // site's extra plots, owner, reservations and mansion entry are
        // released as for any building gone (they kept the dead id).
        self.drop_reservation(lot_id);
        self.estate_building_gone(old, &plot, primary);
        d.clear_lot = false;
        d.own_lot = false;
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mind::IdleMind;

    fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
    }

    fn town() -> World {
        World::new(WorldConfig { landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
    }

    fn vacant_near(w: &World, p: Vec2, lu: LandUse) -> LotId {
        w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.land_use == lu).min_by(|a, b| a.1.center.distance(p).total_cmp(&b.1.center.distance(p))).map(|(id, _)| id).expect("a vacant lot")
    }

    /// A finished building on the vacant lot nearest `p`, with people
    /// living or working in it.
    fn occupied(w: &mut World, p: Vec2, lu: LandUse) -> (LotId, BuildingId) {
        let lot = vacant_near(w, p, lu);
        w.build_on(lot);
        let bid = w.lots[lot].building.unwrap();
        w.finish_construction(bid);
        let mut minds = IdleMind;
        for _ in 0..400 {
            w.tick(&mut minds);
        }
        (lot, bid)
    }

    /// Tick until `done`, at most `limit` ticks; the ticks it took.
    fn run_until(w: &mut World, limit: u64, mut done: impl FnMut(&World) -> bool) -> u64 {
        let mut minds = IdleMind;
        for t in 0..limit {
            if done(w) {
                return t;
            }
            w.tick(&mut minds);
        }
        limit
    }

    /// [r46-estates] The people of a house that is pulled down are out on the
    /// sidewalk before it at once, each on a place of their own.
    #[test]
    fn people_put_out_of_a_house_do_not_stand_in_each_other() {
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential).unwrap();
        let (lot, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Residential);
        let door = w.lots[lot].entrance();
        let ids = super::super::test_util::more_people(&mut w, 60);
        for id in &ids {
            let c = &mut w.citizens[*id];
            (c.inside, c.pos, c.prev_pos, c.activity) = (Some(bid), door, door, Activity::Idle);
        }
        w.demolish(bid);
        assert!(ids.iter().all(|id| w.citizens[*id].inside.is_none()));
        let at: Vec<Vec2> = ids.iter().map(|id| w.citizens[*id].pos).collect();
        let close = (0..at.len()).map(|i| at[..i].iter().filter(|p| p.distance(at[i]) < 0.4).count()).sum::<usize>();
        assert_eq!(close, 0, "pairs of them stand in each other");
        let curb = crate::roads::WaySpec::new(crate::roads::RoadKind::Street, 1, 1, None).widths().corridor - crate::zoning::SIDEWALK;
        for id in &ids {
            let p = w.citizens[*id].pos;
            assert!(p.distance(door) < 17.0 && p.y > curb && !w.lots.values().any(|l| l.contains(p)), "{p} is not on the sidewalk before {door}");
        }
    }

    #[test]
    fn a_bulldozed_building_is_a_demolition_site_for_days_then_clear() {
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        let zone = w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential).unwrap();
        let (_, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Residential);
        let residents = w.buildings[bid].residents.clone();
        assert!(!residents.is_empty(), "people moved in");
        let floors = w.buildings[bid].floors;
        w.drain_events();

        // Bulldoze the zone: its parcels are gone, the building is not.
        w.remove_gesture(zone);
        w.implement();
        let b = w.buildings.get(bid).expect("it does not vanish");
        assert!(b.being_demolished(), "it is a demolition site");
        assert!(b.residents.is_empty() && b.households.is_empty() && b.homes == 0, "nobody lives in a demolition site");
        assert_eq!(b.jobs, Demolition::crew(floors), "the wrecking crew are its jobs");
        for c in &residents {
            assert!(w.citizens.get(*c).is_none_or(|c| c.home.is_none()), "residents leave at once");
        }
        let site_lot = b.lot;
        assert_eq!(w.lots[site_lot].building, Some(bid), "it holds a parcel made for the site");
        assert!(!w.zones.contains_key(w.lots[site_lot].zone));
        assert!(w.lots.values().filter(|l| l.building.is_some()).all(|l| !w.zones.contains_key(l.zone)), "only sites stand where the zone was");
        let days = b.demolition.as_ref().unwrap().days;
        assert!((1.0..=3.0).contains(&days), "1-3 days: {days}");

        // Trucks leave as it comes down; the parcel stays fenced off.
        let mut trucks = 0;
        let mut seen_progress = 0.0f32;
        // [pt-growth] The crew works 08:00-17:00: the days' work is done in
        // that many working hours from now.
        let start = w.clock.tick;
        let due = w.clock.after_work_hours(days * crate::clock::WORK_HOURS_PER_DAY);
        let ticks = run_until(&mut w, 4 * 1440, |w| {
            if let Some(d) = w.buildings.get(bid).and_then(|b| b.demolition.as_ref()) {
                assert!(d.progress >= seen_progress, "the work only goes forward");
                seen_progress = d.progress;
                trucks = trucks.max(w.traffic.cars.values().filter(|c| c.cargo.is_some_and(|c| c.from == bid)).count());
            }
            !w.buildings.contains_key(bid)
        });
        let expected = due - start;
        assert!(ticks + 120 >= expected && ticks <= expected + 120, "cleared after {ticks} ticks, expected about {expected}");
        assert!(trucks > 0, "rubble trucks were on the road");
        assert!(!w.lots.contains_key(site_lot), "the parcel made for the site goes with the rubble");
        assert!(w.drain_events().iter().any(|e| matches!(e, SimEvent::BuildingRemoved(b, _) if *b == bid)));
    }

    #[test]
    fn nothing_is_built_on_a_lot_while_its_building_comes_down() {
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Commercial);
        let (lot, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Commercial);
        let staff = w.buildings[bid].workers.clone();
        w.demolish(bid);
        assert!(w.buildings[bid].business().is_none(), "the business goes with the staff");
        for c in &staff {
            assert!(w.citizens.get(*c).is_none_or(|c| c.work != Some(bid)), "staff are laid off at once");
        }
        let loads = Demolition::loads_for(w.buildings[bid].demolition.as_ref().unwrap().floors);
        let mut minds = IdleMind;
        let mut hauled = 0;
        while w.buildings.contains_key(bid) {
            w.build_on(lot);
            assert_eq!(w.lots[lot].building, Some(bid), "the lot cannot be developed while it is a site");
            hauled = w.buildings[bid].demolition.as_ref().unwrap().loads;
            w.tick(&mut minds);
        }
        assert_eq!(hauled, loads, "every load was hauled before the lot was handed over");
        assert!(w.lots[lot].building.is_none(), "then it is vacant");
        w.build_on(lot);
        assert!(w.lots[lot].building.is_some_and(|b| b != bid), "and can be built on again");
    }

    #[test]
    fn a_civic_take_over_shows_the_clearing_then_its_own_building_site() {
        let mut w = town();
        w.config.civic_sites = true;
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Industrial);
        let lot = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Industrial && l.area() >= transit::DEPOT_MIN_AREA).map(|(id, _)| id).next().expect("a big lot");
        w.build_on(lot);
        let works = w.lots[lot].building.unwrap();
        w.finish_construction(works);
        run_until(&mut w, 400, |_| false);
        let old_floors = w.buildings[works].floors;
        let staff = w.buildings[works].workers.clone();
        let depot = w.build_depot(lot).expect("depot placed");
        assert!(!w.buildings.contains_key(works), "the works hands its clearing to the depot");
        for c in &staff {
            assert!(w.citizens.get(*c).is_none_or(|c| c.work != Some(works)));
        }
        let d = w.buildings[depot].demolition.clone().expect("the depot inherits the clearing");
        assert!(w.buildings[depot].depot && !d.clear_lot && d.floors == old_floors, "what is shown coming down is the old works");
        // [r19-civic] It goes up as a building site once the works is cleared
        // (Harvey: "buildings we want also need to take time to build").
        assert!(w.buildings[depot].construction.as_ref().is_some_and(|c| c.civic.is_some() && c.progress == 0.0), "a building site waits for the clearing");
        assert!(!w.buildings[depot].working_depot(), "no buses from a site");
        assert_eq!(w.lots[lot].building, Some(depot));
        run_until(&mut w, 4 * 1440, |w| w.buildings[depot].demolition.is_none());
        let b = &w.buildings[depot];
        assert!(b.demolition.is_none() && b.depot && b.construction.is_some(), "cleared, then the depot's own site");
        run_until(&mut w, 20 * 1440, |w| w.buildings[depot].construction.is_none());
        let b = &w.buildings[depot];
        assert!(b.construction.is_none() && b.jobs == transit::DEPOT_JOBS && b.working_depot(), "built, and the depot works as placed");
    }

    #[test]
    fn redevelopment_is_a_demolition_then_a_building_site_then_the_new_building() {
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
        w.land_value.fill(0.1);
        let (_, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Residential);
        // [r21-homeless] Somewhere for its tenants to go (`rehousing_room`).
        let lot2 = vacant_near(&mut w, Vec2::new(-100.0, 20.0), LandUse::Residential);
        w.build_on(lot2);
        let other = w.lots[lot2].building.unwrap();
        w.finish_construction(other);
        let (old_floors, old_seed) = (w.buildings[bid].floors, w.buildings[bid].seed);
        assert_eq!(w.buildings[bid].tier, Tier::Low);
        // [r25-tall] The land became dear and a developer's offer is in
        // (the market makes them a few a year: `redevelop_tests`).
        w.land_value.fill(0.95);
        w.buildings[bid].update_rent(0.95);
        assert!(!w.make_offer(bid));
        // [r21-homeless] Its tenants get notice first.
        assert!(w.buildings[bid].demolition.is_none() && w.buildings[bid].notice_until.is_some());
        w.clock.tick += crate::citizens::EVICTION_NOTICE_DAYS * 1440;
        w.land_value.fill(0.95);
        w.redevelopment_pressure();
        let b = &w.buildings[bid];
        let d = b.demolition.clone().expect("the old building comes down first");
        assert!(!d.clear_lot && d.floors == old_floors && d.seed == old_seed && d.tier == Tier::Low);
        assert!(b.tier > Tier::Low && b.construction.as_ref().is_some_and(|c| c.progress == 0.0), "its successor waits");
        assert!(b.residents.is_empty() && b.homes == 0);
        // Clearing: the building site does not start or take deliveries.
        let mut minds = IdleMind;
        while w.buildings[bid].demolition.is_some() {
            let c = w.buildings[bid].construction.as_ref().unwrap();
            assert!(c.progress == 0.0 && !c.ordered, "no building work before the lot is clear");
            w.land_value.fill(0.95);
            w.tick(&mut minds);
        }
        let c = w.buildings[bid].construction.as_ref().expect("then a building site");
        assert!(c.deliveries <= 1, "parts are ordered once the lot is clear");
        assert_eq!(w.buildings[bid].jobs, crate::builders::CREW_SIZE, "the building crew replaces the wrecking crew");
        run_until(&mut w, 15 * 1440, |w| w.buildings[bid].construction.is_none());
        let b = &w.buildings[bid];
        assert!(b.construction.is_none() && b.homes > 0, "and the new building opens");
    }

    #[test]
    fn a_cheap_block_on_dear_land_waits_until_its_tenants_can_be_rehoused() {
        // [r21-homeless] Harvey's new city: 23 blocks (492 households) came
        // down the night the housing crisis ended, all onto the street.
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
        w.land_value.fill(0.1);
        let (_, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Residential);
        let tenants = w.buildings[bid].households.len();
        assert!(tenants > 0);
        // A cheap block going up across the street: no home in it yet.
        let lot2 = vacant_near(&mut w, Vec2::new(-100.0, 20.0), LandUse::Residential);
        w.build_on(lot2);
        let other = w.lots[lot2].building.unwrap();
        // [r25-tall] A developer's offer on dear land (`make_offer`).
        w.land_value.fill(0.95);
        w.buildings[bid].update_rent(0.95);
        assert!(!w.make_offer(bid));
        let b = &w.buildings[bid];
        assert!(b.demolition.is_none() && b.tier == Tier::Low && b.households.len() == tenants, "nobody is put on the street");
        assert!(b.notice_until.is_none() && b.redev_offer.is_none(), "no notice either: the deal is off");
        // It opens: now there is somewhere to go, and the old block goes.
        w.finish_construction(other);
        assert!(w.buildings[other].free_homes() as usize >= tenants && w.buildings[other].tier == Tier::Low);
        w.land_value.fill(0.95);
        assert!(!w.make_offer(bid));
        // [r21-homeless] Notice first: nobody is out yet, nobody new moves in.
        let b = &w.buildings[bid];
        assert!(b.demolition.is_none() && b.notice_until.is_some() && b.free_homes() == 0, "notice given, not torn down");
        assert!(b.households.iter().all(|h| w.households[*h].notice.is_some_and(|n| n.reason == crate::citizens::NoticeReason::Redevelopment)));
        assert!(w.society.homeless.stats.notices_total as usize >= tenants);
        // When the notice runs out (or everyone has found a place) it goes.
        w.clock.tick += crate::citizens::EVICTION_NOTICE_DAYS * 1440;
        w.land_value.fill(0.95);
        w.redevelopment_pressure();
        assert!(w.buildings[bid].demolition.is_some(), "redeveloped once its tenants can move and their notice is up");
        assert!(w.households.values().all(|h| h.home != Some(bid) && (h.home.is_some() || h.notice.is_none())));
    }

    #[test]
    fn a_demolition_survives_save_and_load_and_old_saves_load() {
        let mut w = town();
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(square(10.0, 10.0, 190.0), LandUse::Residential);
        let (lot, bid) = occupied(&mut w, Vec2::new(100.0, 20.0), LandUse::Residential);
        // A save from before demolition sites has no field for them.
        let old = w.to_ron().unwrap().replace("demolition: None,", "");
        assert!(!old.contains("demolition"));
        assert!(World::from_ron(&old).is_ok_and(|o| o.buildings.values().all(|b| b.demolition.is_none())));
        w.demolish(bid);
        run_until(&mut w, 600, |_| false);
        let before = w.buildings[bid].demolition.clone().unwrap();
        assert!(before.progress > 0.1 && before.progress < 0.9, "{}", before.progress);
        let mut back = World::from_ron(&w.to_ron().unwrap()).expect("loads");
        assert_eq!(back.buildings[bid].demolition.as_ref(), Some(&before));
        assert_eq!(back.lots[lot].building, Some(bid));
        assert!(back.buildings[bid].being_demolished() && back.buildings[bid].homes == 0);
        run_until(&mut back, 4 * 1440, |w| !w.buildings.contains_key(bid));
        assert!(!back.buildings.contains_key(bid) && back.lots[lot].building.is_none(), "it clears after loading");
    }

    #[test]
    fn a_station_over_several_buildings_clears_them_on_its_own_ground() {
        let mut w = town();
        w.economy.treasury = 500_000.0;
        w.add_road(&[Vec2::new(-100.0, 0.0), Vec2::new(1000.0, 0.0)], 1, 1);
        w.add_zone(vec![Vec2::new(150.0, 10.0), Vec2::new(330.0, 10.0), Vec2::new(330.0, 90.0), Vec2::new(150.0, 90.0)], LandUse::Commercial);
        let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.center.distance(Vec2::new(240.0, 40.0)) < 60.0).map(|(id, _)| id).collect();
        assert!(lots.len() >= 2);
        let mut shops = Vec::new();
        for l in lots {
            w.build_on(l);
            let b = w.lots[l].building.unwrap();
            w.finish_construction(b);
            shops.push(b);
        }
        let station = w.place_rail_facility(crate::rail::RailFacility::Station, Vec2::new(240.0, 40.0)).expect("station");
        let fp = w.facilities.values().find(|f| f.building == Some(station)).unwrap().footprint();
        // [r19-flags] Flag 28: the shops come down first, as the station's
        // clearing on its own ground (it used to stand at once).
        assert!(w.buildings[station].demolition.as_ref().is_some_and(|d| !d.clear_lot), "the station clears the shops first");
        // Every building and lot agree, and nothing else stands on the
        // station's ground: the shops under it went into its clearing.
        for (id, b) in w.buildings.iter() {
            assert_eq!(w.lots[b.lot].building, Some(id));
            if id != station {
                assert!(!point_in_polygon(w.lots[b.lot].center, &fp), "a site left on the station's ground");
            }
        }
        assert!(w.buildings[station].rail.is_some());
    }
}
