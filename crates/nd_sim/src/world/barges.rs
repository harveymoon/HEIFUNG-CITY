//! [r22-islands] Works barges: building sites no road reaches (an island
//! with no bridge or ferry yet, a street pocket cut off by the water) get
//! their loads over the water, as real island jobs do (Harvey's flag 1 of
//! 2026-11-29: the island's ferry port could not be built because it was
//! not connected).
//!
//! A load for such a site that finds no road (`dispatch_truck_held`) goes
//! to the nearest working quay, pier, ferry terminal or marina the city's
//! lorries reach (or, with none, to the builder's own landing on the
//! mainland shore: slower and dearer) and onto a works barge: a deck barge
//! with its wheelhouse aft and a bow ramp, a real boat on the water
//! (`Boat` with `Mooring::Works`). It loads for a while (other loads for
//! the same site join it), sails by day, beaches at the shore by the site
//! (or ties up at a jetty or dock there), unloads, and the loads are
//! delivered as a lorry's would be: the site's stages show them "on the
//! way" until then. The crew rides out with it. The hire is paid by
//! whoever pays for the site's materials (the treasury for the city's own
//! structures). The barge goes back and is gone.
//!
//! Nothing here draws from the world's random stream.

use super::*;
use crate::boats::{Boat, BoatId, BoatKind, Landing, Leg, Mooring, Trip};
use crate::traffic::{CarId, Cargo};
use serde::{Deserialize, Serialize};

/// Minutes a barge loads at a quay after its first load comes (others for
/// the same site join it), and at the builder's own landing (no crane:
/// slower).
pub const LOAD_MINUTES: u64 = 45;
pub const YARD_LOAD_MINUTES: u64 = 100;
/// Minutes to unload at the landing, and more for every metre the loads go
/// on ashore to the site (a telehandler up the beach).
pub const UNLOAD_MINUTES: u64 = 30;
pub const UNLOAD_PER_METRE: f32 = 0.06;
/// Barges sail between these hours (works boats by day).
pub const FIRST_SAILING: u64 = 6;
pub const LAST_SAILING: u64 = 19;
/// The hire of a barge for one run from a quay, and of a landing craft
/// from the builder's own landing (dearer).
pub const BARGE_HIRE: f32 = 650.0;
pub const YARD_HIRE: f32 = 1_400.0;
/// A site is served by barge when the shore is this near (metres, the way
/// the loads go on ashore).
pub const ASHORE_MAX: f32 = 400.0;
/// Works barges on the water at once, the whole town.
pub const MAX_BARGES: usize = 16;
/// [r31-faraway] (r25-flags review) Lorry loads one works barge takes on a
/// run (a deck barge's worth); more loads wait for the next barge.
pub const BARGE_LOADS: usize = 10;
/// [r25-flags] (PT30-12) A barge loading at a quay also takes the loads of
/// another site whose own landing is within this of where it lands
/// (metres): one barge serves the sites round a cove, as on real island
/// jobs. It was one barge to a site, and a town with thirty island sites
/// had all `MAX_BARGES` out all day: the rest were turned away hour after
/// hour ("delivery trucks can't get here") and some never got a turn.
pub const SHARE_LANDING: f32 = 160.0;
/// A sailing longer than this is not offered (metres).
const SAIL_MAX: f32 = 12_000.0;

/// What a works barge is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BargePhase {
    /// Alongside at the quay, loading.
    #[default]
    Loading,
    /// Under way to the landing by the site.
    Sailing,
    /// Beached (or alongside) at the landing, unloading.
    Unloading,
    /// Back to the quay, empty.
    Returning,
}

impl BargePhase {
    pub fn key(self) -> &'static str {
        match self {
            BargePhase::Loading => "loading",
            BargePhase::Sailing => "sailing",
            BargePhase::Unloading => "unloading",
            BargePhase::Returning => "returning",
        }
    }
}

/// A works barge's run: the site it serves, where it loads, where it
/// lands and what it carries.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BargeRun {
    pub site: BuildingId,
    /// The quay's building (None: the builder's own landing).
    #[serde(default)]
    pub from: Option<BuildingId>,
    /// "Harbourside Marina", "the builder's landing by Kowloon Grocers".
    pub from_name: String,
    pub landing: Landing,
    /// The way from the quay to the landing.
    pub path: Vec<Vec2>,
    pub loads: Vec<Cargo>,
    pub phase: BargePhase,
    /// Tick the phase ends (loading, unloading).
    pub until: u64,
    /// Site crew aboard.
    #[serde(default)]
    pub crew: u16,
    /// What its hire cost.
    #[serde(default)]
    pub hire: f32,
}

impl PartialEq for BargeRun {
    fn eq(&self, o: &Self) -> bool {
        let same_loads = self.loads.len() == o.loads.len() && self.loads.iter().zip(&o.loads).all(|(a, b)| a.from == b.from && a.to == b.to && a.resource == b.resource && a.amount == b.amount && a.price == b.price);
        self.site == o.site && self.from == o.from && self.from_name == o.from_name && self.landing == o.landing && self.path == o.path && same_loads && self.phase == o.phase && self.until == o.until && self.crew == o.crew && self.hire == o.hire
    }
}

/// The town's works barges, today and all time (`PrivateBoats::barges`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BargeStats {
    pub runs_today: u32,
    pub loads_today: u32,
    pub hire_today: f32,
    pub runs_yesterday: u32,
    pub loads_yesterday: u32,
    pub hire_yesterday: f32,
    pub runs_total: u32,
    pub loads_total: u32,
    pub hire_total: f32,
    /// [r23-islands] Crew rides on the works boats (out or back).
    #[serde(default)]
    pub crew_rides_today: u32,
    #[serde(default)]
    pub crew_rides_yesterday: u32,
    #[serde(default)]
    pub crew_rides_total: u32,
}

/// [r23-islands] A lorry on its way to the quay with a load for a works
/// barge (`PrivateBoats::barge_feeders`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BargeFeeder {
    pub car: CarId,
    pub quay: BuildingId,
    pub site: BuildingId,
    pub since: u64,
}

/// [r23-islands] A site crew member's ride on the works boat: out from
/// the quay to the site (`out`), or back from the site to the quay and on
/// to `target`. `until` 0: still on the way to the quay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrewRide {
    pub citizen: crate::citizens::CitizenId,
    pub site: BuildingId,
    pub quay: BuildingId,
    pub out: bool,
    pub until: u64,
    pub target: BuildingId,
    pub purpose: crate::citizens::Purpose,
}

/// [r23-islands] Minutes to get aboard and ashore again on a crew ride.
pub const CREW_BOARD_MINUTES: u64 = 6;

/// [r23-islands] A barge loading for a site waits this long past its time
/// for a lorry still on the road to it (minutes).
pub const FEEDER_WAIT: u64 = 120;

/// Where a barge for a site would load and land, and the way.
#[derive(Clone, Debug)]
pub struct BargePlan {
    pub from: Option<BuildingId>,
    pub from_name: String,
    pub start: Vec2,
    pub start_yaw: f32,
    pub landing: Landing,
    pub path: Vec<Vec2>,
}

impl World {
    /// [r22-islands] Where a works barge would land for site `bid`: the
    /// shore nearest it (or a jetty or working dock near it), when the
    /// loads would go no more than `ASHORE_MAX` on from there. Cheap (no
    /// sailing worked out): for the builders' check.
    pub fn barge_landing(&self, bid: BuildingId) -> Option<Landing> {
        let lot = self.building_lot(bid)?;
        let r = lot.polygon.iter().map(|q| q.distance(lot.center)).fold(0.0f32, f32::max);
        self.landings_near(lot.center, BoatKind::WorksBarge, None)
            .into_iter()
            // Not at another dock still being built (its pier is not there).
            .filter(|l| l.building.is_none_or(|b| b == bid || self.ports.port_of(b).is_none_or(|p| !p.site)))
            .find(|l| l.ashore <= ASHORE_MAX + r)
    }

    /// [r22-islands] Is `bid` a site no road from the city reaches (its
    /// stop is on no street network a lorry from the city's ways in can
    /// drive)? False when the city has no way in by road at all.
    pub fn site_off_the_roads(&self, bid: BuildingId) -> bool {
        let nets = self.supply_networks();
        if nets.is_empty() {
            return false;
        }
        let Some((seg, _)) = self.truck_stop(bid) else { return true };
        let Some(s) = self.roads.try_segment(seg).filter(|s| s.alive && s.is_street()) else { return true };
        ![s.a, s.b].into_iter().any(|n| self.drive_component(n).is_some_and(|c| nets.contains(&c)))
    }

    /// [r22-islands] For probes: a site no road reaches that is on an
    /// island (a walk network of its own with or without boats).
    pub fn island_site(&self, bid: BuildingId) -> bool {
        self.buildings.get(bid).is_some_and(|b| b.construction.is_some()) && (self.island_of(bid).is_some() || self.site_off_the_roads(bid))
    }

    /// [r22-islands] The best barge run for site `bid`: from the nearest
    /// working dock the city's lorries reach with a way over the water to
    /// the landing, else from the builder's own landing on the shore of
    /// the city's streets. None when no landing or no water way.
    pub fn barge_plan(&self, bid: BuildingId) -> Option<BargePlan> {
        let landing = self.barge_landing(bid)?;
        let (_, beam) = BoatKind::WorksBarge.size();
        // A dock on the site's own streets is no help: a lorry would drive.
        let own = self.site_drive_comp(bid);
        let mut docks: Vec<(f32, BuildingId, Vec2, Vec2)> = self
            .ports
            .ports
            .values()
            .filter(|p| p.works() && p.road_connected && !p.site)
            .filter_map(|p| {
                let b = p.building.filter(|b| *b != bid)?;
                // Not a dock on the site's own island.
                if self.island_of(b).is_some() && self.island_of(b) == self.island_of(bid) {
                    return None;
                }
                if own.is_some() && self.site_drive_comp(b) == own {
                    return None;
                }
                let start = [beam * 0.5 + 4.0, beam * 0.5 + 10.0, beam + 18.0].into_iter().map(|o| p.pier[1] + p.seaward * o).find(|q| self.landscape.is_water(*q))?;
                Some((start.distance(landing.at), b, start, p.seaward))
            })
            .collect();
        docks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut best: Option<(f32, BargePlan)> = None;
        for (crow, b, start, sea) in docks.into_iter().take(4) {
            if best.as_ref().is_some_and(|(m, _)| crow >= *m) {
                break;
            }
            let Some(path) = self.barge_way(start, landing.at) else { continue };
            let metres = crate::geom::path_length(&path);
            if best.as_ref().is_none_or(|(m, _)| metres < *m) {
                let name = self.buildings.get(b).map_or_else(|| "the quay".to_string(), |x| x.name.clone());
                best = Some((metres, BargePlan { from: Some(b), from_name: name, start, start_yaw: sea.y.atan2(sea.x), landing: landing.clone(), path }));
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
        self.yard_plan(bid, landing)
    }

    /// The builder's own landing: the shore of a lot on the city's streets
    /// nearest the site's landing, a landing craft loaded off the bank.
    fn yard_plan(&self, bid: BuildingId, landing: Landing) -> Option<BargePlan> {
        let nets = self.supply_networks();
        // With no way in by road there is no mainland to load on.
        if nets.is_empty() {
            return None;
        }
        let own = self.site_drive_comp(bid);
        let (_, beam) = BoatKind::WorksBarge.size();
        let mut lots: Vec<(f32, LotId)> = self
            .lots
            .iter()
            .filter(|(_, l)| l.shore.is_waterfront())
            .filter(|(_, l)| {
                let c = self.drive_component(l.access_node);
                c.is_some() && c != own && c.is_some_and(|c| nets.contains(&c))
            })
            .map(|(id, l)| (l.center.distance(landing.at), id))
            .collect();
        lots.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, lid) in lots.into_iter().take(4) {
            let l = &self.lots[lid];
            let r = l.polygon.iter().map(|q| q.distance(l.center)).fold(0.0f32, f32::max);
            let Some(s) = self.landscape.nearest_shore(l.center, r + 30.0).filter(|s| crate::shore::navigable(s.water.kind, s.water.width)) else { continue };
            let Some(start) = [beam * 0.5 + 3.0, beam * 0.5 + 8.0, beam + 14.0].into_iter().map(|o| s.point + s.seaward * o).find(|q| self.landscape.is_water(*q)) else { continue };
            let Some(path) = self.barge_way(start, landing.at) else { continue };
            let by = l.building.and_then(|b| self.buildings.get(b)).map(|b| b.name.clone()).or_else(|| self.roads.nearest_street(l.center).and_then(|(sid, _, _)| self.streets.of(sid).map(|s| s.name.clone()))).unwrap_or_else(|| "the shore".to_string());
            return Some(BargePlan { from: None, from_name: format!("the builder's own landing by {by}"), start, start_yaw: s.seaward.y.atan2(s.seaward.x), landing, path });
        }
        None
    }

    /// The street network a building's lorries stop on.
    fn site_drive_comp(&self, bid: BuildingId) -> Option<u32> {
        let (seg, _) = self.truck_stop(bid)?;
        let s = self.roads.try_segment(seg).filter(|s| s.alive)?;
        self.drive_component(s.a).or_else(|| self.drive_component(s.b))
    }

    /// The way over the water from `a` to `b`, pulled taut.
    fn barge_way(&self, a: Vec2, b: Vec2) -> Option<Vec<Vec2>> {
        let mut way = vec![a];
        if !self.clear_water(a, b) {
            let route = self.landscape.water_route(a, Some(b))?;
            way.extend(route.into_iter().skip(1));
        }
        if way.last().is_none_or(|q| q.distance(b) > 1.0) {
            way.push(b);
        }
        // [r39-people] (PT31-14) Around the beaches and piers on the way.
        let mut path = self.fairways().keep(&self.taut(&way), crate::boats::BoatKind::WorksBarge.hull());
        path.dedup_by(|x, y| x.distance(*y) < 0.5);
        let metres = crate::geom::path_length(&path);
        (path.len() >= 2 && metres <= SAIL_MAX).then_some(path)
    }

    /// [r25-flags] Does barge run `r` take loads for `site`: its own site,
    /// one it already has a load for, or one whose landing is close by
    /// its own (`SHARE_LANDING`)?
    /// [r31-faraway] Not once it holds [`BARGE_LOADS`].
    fn barge_takes(&self, r: &BargeRun, site: BuildingId) -> bool {
        if r.loads.len() >= BARGE_LOADS {
            return false;
        }
        r.site == site || r.loads.iter().any(|k| k.to == site) || self.barge_landing(site).is_some_and(|l| l.at.distance(r.landing.at) <= SHARE_LANDING)
    }

    /// [r25-flags] The barge loading now that takes loads for `site`: its
    /// own first, else one loading for a neighbour (`barge_takes`).
    fn barge_loading_for(&self, site: BuildingId) -> Option<BoatId> {
        let loading = |b: &Boat| b.barge.as_ref().filter(|r| r.phase == BargePhase::Loading).cloned();
        if let Some((id, _)) = self.boats.boats.iter().find(|(_, b)| loading(b).is_some_and(|r| r.site == site && r.loads.len() < BARGE_LOADS)) {
            return Some(id);
        }
        // Only where no road reaches (a site on the roads never asks).
        let mut near: Vec<BoatId> = self.boats.boats.iter().filter(|(_, b)| b.barge.as_ref().is_some_and(|r| r.phase == BargePhase::Loading && r.site != site)).map(|(id, _)| id).collect();
        near.sort();
        near.into_iter().find(|id| self.boats.boats[*id].barge.as_ref().is_some_and(|r| self.barge_takes(r, site)))
    }

    /// [r22-islands] A load for site `cargo.to` that no road reaches: onto
    /// the works barge loading for it, or a new barge. True when it went
    /// (the site's stages show it on the way); false when no barge can
    /// serve the site (no landing, no water way, too many out).
    pub(in crate::world) fn queue_barge_load(&mut self, cargo: Cargo) -> bool {
        let site = cargo.to;
        if self.buildings.get(site).and_then(|b| b.construction.as_ref()).is_none() {
            return false;
        }
        // The barge loading for this site takes it.
        let loading = self.barge_loading_for(site);
        if let Some(id) = loading {
            if let Some(r) = self.boats.boats[id].barge.as_mut() {
                r.loads.push(cargo);
            }
            self.barge_accepted(site);
            return true;
        }
        if self.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count() >= MAX_BARGES {
            return false;
        }
        let Some(plan) = self.barge_plan(site) else { return false };
        let tick = self.clock.tick;
        let wait = if plan.from.is_some() { LOAD_MINUTES } else { YARD_LOAD_MINUTES };
        let seed = crate::hash::mix2(key64(site), tick ^ 0xBA26E);
        // [r25-flags] Numbered by the barges out too (runs are counted as
        // they sail: every barge loading at once was "Works Barge 78").
        let n = self.boats.barges.runs_total + 1 + self.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count() as u32;
        let name = format!("Works Barge {}", n % 90 + 10);
        self.boats.boats.insert(Boat {
            kind: BoatKind::WorksBarge,
            name,
            owner: Default::default(),
            dock: plan.from.unwrap_or(site),
            // Never a marina's berth number.
            slot: u16::MAX,
            mooring: Mooring::Works,
            jetty: None,
            berth: plan.start,
            berth_yaw: plan.start_yaw,
            seed,
            trip: None,
            trips: 0,
            last_home: 0,
            port: plan.from,
            duty: None,
            barge: Some(BargeRun { site, from: plan.from, from_name: plan.from_name, landing: plan.landing, path: plan.path, loads: vec![cargo], phase: BargePhase::Loading, until: tick + wait, crew: 0, hire: 0.0 }),
            clear: Default::default(),
            ..Default::default()
        });
        self.barge_accepted(site);
        true
    }

    /// [r25-flags] (PT30-12) Why a load for site `bid` could not go by
    /// works barge now, in words; None when a barge would take it.
    pub fn barge_refusal(&self, bid: BuildingId) -> Option<String> {
        self.buildings.get(bid)?.construction.as_ref()?;
        if self.barge_loading_for(bid).is_some() {
            return None;
        }
        let out = self.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count();
        if out >= MAX_BARGES {
            return Some(format!("all {MAX_BARGES} works barges are out"));
        }
        if self.barge_landing(bid).is_none() {
            return Some(format!("no shore, jetty or dock within {ASHORE_MAX:.0} m of the plot for a barge to land at"));
        }
        if self.barge_plan(bid).is_none() {
            return Some("no way over the water from a working quay or the city's shore to its landing".into());
        }
        None
    }

    /// [r23-islands] The lorry leg of a barge load: a route from `origin`
    /// to the quay the site's barge loads at (the one loading for it now,
    /// or the one a new barge would take). None when no barge from a quay
    /// serves the site or no road reaches that quay.
    pub(in crate::world) fn barge_feeder_route(&self, origin: super::market::TruckOrigin, site: BuildingId) -> Option<((Vec<crate::traffic::LaneId>, f32, f32), BuildingId)> {
        self.buildings.get(site)?.construction.as_ref()?;
        let loading = self.barge_loading_for(site).and_then(|id| self.boats.boats[id].barge.as_ref()).map(|r| r.from);
        let quay = match loading {
            Some(from) => from?,
            None => match self.boats.barge_feeders.iter().find(|f| f.site == site) {
                Some(f) => f.quay,
                None => {
                    if self.boats.boats.values().filter(|b| b.mooring == Mooring::Works).count() >= MAX_BARGES {
                        return None;
                    }
                    self.barge_plan(site)?.from?
                }
            },
        };
        let (from_seg, from_pt) = match origin {
            super::market::TruckOrigin::Building(b) => self.truck_stop(b)?,
            super::market::TruckOrigin::CityEdge => {
                let entry = self.entry_node_const()?;
                let node = self.roads.node(entry);
                let seg = *node.segments.iter().find(|&&s| self.roads.segment(s).alive)?;
                (seg, node.pos)
            }
        };
        let (qs, qp) = self.truck_stop(quay)?;
        let r = self.traffic.net.find_route(from_seg, from_pt, qs, qp)?;
        Some((r, quay))
    }

    /// [r23-islands] Lorry `car` set off for `quay` with a load for `site`.
    pub(in crate::world) fn barge_feeder_out(&mut self, car: CarId, quay: BuildingId, site: BuildingId) {
        let since = self.clock.tick;
        self.boats.barge_feeders.push(BargeFeeder { car, quay, site, since });
        self.barge_accepted(site);
    }

    /// [r23-islands] Lorry `car` is at the quay: if it carries a barge
    /// load, the load goes aboard the barge loading for its site (or a new
    /// one; with none to be had, the site waits as any unsupplied site
    /// does). Returns the quay.
    pub(in crate::world) fn barge_feeder_arrived(&mut self, car: CarId) -> Option<BuildingId> {
        let k = self.boats.barge_feeders.iter().position(|f| f.car == car)?;
        let fd = self.boats.barge_feeders.remove(k);
        let cargo = self.traffic.cars.get(car).and_then(|c| c.cargo)?;
        let color = self.traffic.cars.get(car).map_or(0, |c| c.color);
        if !self.queue_barge_load(cargo) {
            self.site_unsupplied(cargo, super::market::TruckOrigin::Building(fd.quay), color);
        }
        Some(fd.quay)
    }

    /// [r23-islands] The quay a site's crew sail from: the one its barge
    /// (loading, under way or unloading) or its lorries use, else the one
    /// a new barge would take.
    fn crew_quay(&self, site: BuildingId) -> Option<BuildingId> {
        if let Some(q) = self.site_barge(site).and_then(|(_, b)| b.barge.as_ref()).and_then(|r| r.from) {
            return Some(q);
        }
        if let Some(f) = self.boats.barge_feeders.iter().find(|f| f.site == site) {
            return Some(f.quay);
        }
        self.barge_plan(site)?.from
    }

    /// [r23-islands] Minutes on the water from `quay` to `site`'s landing.
    fn crew_crossing(&self, quay: BuildingId, site: BuildingId) -> u64 {
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        let (Some(a), Some(l)) = (self.building_entrance(quay), self.barge_landing(site)) else { return 30 };
        let metres = a.distance(l.at) * 1.3;
        (metres / (BoatKind::WorksBarge.cruise_mps() * tps)).ceil() as u64 + CREW_BOARD_MINUTES
    }

    /// [r23-islands] `travel_with` found no way for `id` to `target`: when
    /// `id` works at a site no road reaches and is going there (to the
    /// quay first, then out on the works boat) or home from there (aboard
    /// at the landing, ashore at the quay, then on), the ride is set up
    /// and true.
    pub(in crate::world) fn crew_boat(&mut self, id: crate::citizens::CitizenId, from: Vec2, target: BuildingId, purpose: crate::citizens::Purpose) -> bool {
        let Some(c) = self.citizens.get(id) else { return false };
        let Some(site) = c.work.filter(|w| self.buildings.get(*w).is_some_and(|b| b.construction.is_some())) else { return false };
        // With a ferry to the island the crew take that (or wait for it).
        if self.boats.crew_rides.iter().any(|r| r.citizen == id) || !self.site_off_the_roads(site) || self.island_supplied(site) {
            return false;
        }
        let near_site = c.inside == Some(site) || self.building_entrance(site).is_some_and(|e| e.distance(from) < 60.0);
        let Some(quay) = self.crew_quay(site) else { return false };
        let tick = self.clock.tick;
        if target == site && !near_site {
            self.boats.crew_rides.push(CrewRide { citizen: id, site, quay, out: true, until: 0, target, purpose });
            self.travel_with(id, Some(quay), crate::citizens::Purpose::ToStop, true, false, true);
            let going = self.citizens.get(id).is_some_and(|c| c.activity.is_traveling() || c.to_car.is_some() || c.transit.is_some());
            if !going {
                self.boats.crew_rides.retain(|r| r.citizen != id);
            }
            return going;
        }
        if near_site && target != site {
            let until = tick + self.crew_crossing(quay, site);
            let name = self.buildings.get(quay).map(|b| b.name.clone()).unwrap_or_default();
            self.boats.crew_rides.push(CrewRide { citizen: id, site, quay, out: false, until, target, purpose });
            self.boats.barges.crew_rides_today += 1;
            self.boats.barges.crew_rides_total += 1;
            let c = &mut self.citizens[id];
            c.inside = Some(site);
            c.activity = crate::citizens::Activity::Idle;
            c.next_decision_tick = until + 2;
            c.thought = format!("On the works boat back to {name}.");
            return true;
        }
        false
    }

    /// [r23-islands] `id` reached quay `b` for the works boat: aboard,
    /// out to the site.
    pub(in crate::world) fn crew_board(&mut self, id: crate::citizens::CitizenId, b: BuildingId) -> bool {
        let Some(k) = self.boats.crew_rides.iter().position(|r| r.citizen == id && r.quay == b && r.out && r.until == 0) else { return false };
        let site = self.boats.crew_rides[k].site;
        let until = self.clock.tick + self.crew_crossing(b, site);
        self.boats.crew_rides[k].until = until;
        self.boats.barges.crew_rides_today += 1;
        self.boats.barges.crew_rides_total += 1;
        let name = self.buildings.get(site).map(|b| b.name.clone()).unwrap_or_default();
        let c = &mut self.citizens[id];
        c.inside = Some(b);
        c.activity = crate::citizens::Activity::Idle;
        c.next_decision_tick = until + 2;
        c.thought = format!("On the works boat out to the {name} site.");
        true
    }

    /// [r23-islands] Every tick: crew rides that are over put their
    /// riders ashore, at the site (walking in) or at the quay (going on).
    fn step_crew_rides(&mut self) {
        let tick = self.clock.tick;
        let citizens = &self.citizens;
        // Riders gone (moved away, died) or stuck on the way to the quay
        // for half a day are dropped.
        self.boats.crew_rides.retain(|r| citizens.contains_key(r.citizen) && (r.until > 0 || citizens[r.citizen].activity.is_traveling() || citizens[r.citizen].to_car.is_some() || citizens[r.citizen].transit.is_some()));
        if !self.boats.crew_rides.iter().any(|r| r.until > 0 && tick >= r.until) {
            return;
        }
        let (due, keep): (Vec<CrewRide>, Vec<CrewRide>) = std::mem::take(&mut self.boats.crew_rides).into_iter().partition(|r| r.until > 0 && tick >= r.until);
        self.boats.crew_rides = keep;
        for r in due {
            let (ashore, name) = if r.out { (r.site, self.buildings.get(r.quay).map(|b| b.name.clone())) } else { (r.quay, self.buildings.get(r.site).map(|b| b.name.clone())) };
            let Some(at) = self.building_entrance(ashore).filter(|_| self.buildings.contains_key(r.target)) else {
                if let Some(c) = self.citizens.get_mut(r.citizen) {
                    c.inside = None;
                    c.next_decision_tick = tick + 1;
                }
                continue;
            };
            let c = &mut self.citizens[r.citizen];
            c.inside = None;
            c.pos = at;
            c.prev_pos = at;
            c.next_decision_tick = tick + 1;
            if r.out {
                c.remember(tick, format!("Rode the works boat out from {} to the site.", name.unwrap_or_default()));
                c.mode = crate::citizens::TravelMode::Walk;
                c.activity = crate::citizens::Activity::Traveling { to: Some(r.target), purpose: r.purpose, path: vec![at], idx: 0 };
            } else {
                c.activity = crate::citizens::Activity::Idle;
                self.travel_with(r.citizen, Some(r.target), r.purpose, true, false, true);
            }
        }
    }

    /// A lorry still on the road to the quay with a load barge run `r`
    /// takes (its own site's, or a neighbour's bound for the same quay).
    /// [r31-faraway] None once the barge is full: those loads go on the
    /// next barge, so a full one does not wait for them.
    pub(in crate::world) fn feeder_due(&self, r: &BargeRun) -> bool {
        if r.loads.len() >= BARGE_LOADS {
            return false;
        }
        self.boats.barge_feeders.iter().any(|f| self.traffic.cars.contains_key(f.car) && (f.site == r.site || (Some(f.quay) == r.from && self.barge_takes(r, f.site))))
    }

    /// The site's load went to a barge: not held for want of deliveries.
    fn barge_accepted(&mut self, site: BuildingId) {
        if let Some(c) = self.buildings.get_mut(site).and_then(|b| b.construction.as_mut()) {
            if c.blocked == Some(crate::buildings::SiteBlock::Deliveries) {
                c.blocked = None;
            }
        }
    }

    /// [r22-islands] Every tick: the works barges load, sail, unload and
    /// go back.
    pub(in crate::world) fn step_barges(&mut self) {
        if !self.boats.crew_rides.is_empty() {
            self.step_crew_rides();
        }
        let ids: Vec<BoatId> = self.boats.boats.iter().filter(|(_, b)| b.mooring == Mooring::Works).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        let hour = self.clock.hour();
        let tps = self.config.traffic_seconds_per_tick.max(0.01);
        // [r23-islands] A lorry gone from the road (rescued, scrapped) is
        // no longer coming.
        if !self.boats.barge_feeders.is_empty() {
            let cars = &self.traffic.cars;
            self.boats.barge_feeders.retain(|f| cars.contains_key(f.car));
        }
        for id in ids {
            let Some(run) = self.boats.boats.get(id).and_then(|b| b.barge.clone()) else {
                self.boats.boats.remove(id);
                continue;
            };
            // The site gone (bulldozed, opened another way): its loads go
            // where they would have gone, and the barge home.
            // [r25-flags] (or any site it carries for still building)
            let live = std::iter::once(run.site).chain(run.loads.iter().map(|k| k.to)).any(|s| self.buildings.get(s).is_some_and(|b| b.construction.is_some()));
            match run.phase {
                BargePhase::Loading => {
                    if !live {
                        self.barge_drop_loads(id);
                        self.boats.boats.remove(id);
                        continue;
                    }
                    // [r31-faraway] The lorries on their way are looked for
                    // only once it could sail (it was every tick).
                    if tick >= run.until && (FIRST_SAILING..LAST_SAILING).contains(&hour) && !(tick < run.until + FEEDER_WAIT && self.feeder_due(&run)) {
                        self.barge_sails(id);
                    }
                }
                BargePhase::Sailing | BargePhase::Returning => {
                    let (arrived, home) = {
                        let b = &mut self.boats.boats[id];
                        let kind = b.kind;
                        let Some(t) = b.trip.as_mut() else { continue };
                        t.prev_s = t.s;
                        let len = t.length();
                        let slow = t.s < 30.0 || len - t.s < 40.0;
                        let v = if slow { 1.8 } else { kind.cruise_mps() } * tps;
                        if t.leg == Leg::Back {
                            t.s = (t.s - v).max(0.0);
                            (false, t.s <= 0.0)
                        } else {
                            t.s = (t.s + v).min(len);
                            (t.s >= len - 1e-3, false)
                        }
                    };
                    if home {
                        self.boats.boats.remove(id);
                    } else if arrived {
                        let ashore = run.landing.ashore;
                        let b = &mut self.boats.boats[id];
                        if let Some(t) = b.trip.as_mut() {
                            t.leg = Leg::Stay;
                            // [r23-islands] Harvey's flag 1 of 2026-11-30: the
                            // pose is drawn between last tick and this one;
                            // left apart, a docked barge crept forward and
                            // snapped back every tick of the unload.
                            t.prev_s = t.s;
                        }
                        if let Some(r) = b.barge.as_mut() {
                            r.phase = BargePhase::Unloading;
                            r.until = tick + UNLOAD_MINUTES + (ashore * UNLOAD_PER_METRE).ceil() as u64;
                        }
                    }
                }
                BargePhase::Unloading => {
                    if let Some(t) = self.boats.boats[id].trip.as_mut() {
                        t.prev_s = t.s;
                    }
                    if tick < run.until {
                        continue;
                    }
                    self.barge_drop_loads(id);
                    let b = &mut self.boats.boats[id];
                    if let Some(t) = b.trip.as_mut() {
                        t.leg = Leg::Back;
                        t.prev_s = t.s;
                    }
                    if let Some(r) = b.barge.as_mut() {
                        r.phase = BargePhase::Returning;
                    }
                }
            }
        }
    }

    /// Cast off: the hire paid, the crew aboard, under way.
    fn barge_sails(&mut self, id: BoatId) {
        let tick = self.clock.tick;
        let Some(run) = self.boats.boats.get(id).and_then(|b| b.barge.clone()) else { return };
        let hire = if run.from.is_some() { BARGE_HIRE } else { YARD_HIRE };
        // [r31-faraway] (r25-flags review) Every site with loads aboard
        // pays its share of the hire, by its loads (it was the calling
        // site alone).
        for (site, part) in hire_shares(run.site, &run.loads, hire) {
            let civic = self.buildings.get(site).and_then(|b| b.construction.as_ref()).is_some_and(|c| c.civic.is_some());
            let yard = self.buildings.get(site).and_then(|b| b.construction.as_ref()).and_then(|c| c.contract.as_ref()).and_then(|k| k.local()).filter(|y| self.is_contractor(*y));
            let payer = if civic {
                crate::bank::Account::Treasury
            } else {
                match yard {
                    Some(y) => crate::bank::Account::Business(y),
                    None => self.site_payer(site),
                }
            };
            self.transfer(payer, crate::bank::Account::Outside, part, crate::bank::Kind::Building);
            if let Some(z) = yard.and_then(|y| self.buildings.get_mut(y)).and_then(|b| b.business_mut()) {
                z.spend_today += part;
            }
        }
        let crew = self.buildings.get(run.site).map_or(0, |b| b.workers.len() as u16);
        let (name, site_name) = (self.boats.boats[id].name.clone(), self.buildings.get(run.site).map(|b| b.name.clone()).unwrap_or_default());
        let b = &mut self.boats.boats[id];
        b.trip = Some(Trip { purpose: crate::boats::Purpose::Call, to: run.landing.name.clone(), place: Some(run.site), path: run.path.clone(), s: 0.0, prev_s: 0.0, leg: Leg::Out, stay: 0, started: tick, turn_by: u64::MAX });
        b.trips += 1;
        if let Some(r) = b.barge.as_mut() {
            r.phase = BargePhase::Sailing;
            r.crew = crew;
            r.hire = hire;
        }
        let st = &mut self.boats.barges;
        st.runs_today += 1;
        st.runs_total += 1;
        st.loads_today += run.loads.len() as u32;
        st.loads_total += run.loads.len() as u32;
        st.hire_today += hire;
        st.hire_total += hire;
        // The crew remember the ride out.
        let workers = self.buildings.get(run.site).map(|b| b.workers.clone()).unwrap_or_default();
        for w in workers.into_iter().take(4) {
            if let Some(c) = self.citizens.get_mut(w) {
                c.remember(tick, format!("Rode the {name} out from {} to the {site_name} site with the materials.", run.from_name));
            }
        }
    }

    /// The barge's loads come ashore: delivered to the site as a lorry's
    /// would be (or, the site gone, where any load goes then).
    fn barge_drop_loads(&mut self, id: BoatId) {
        let loads = match self.boats.boats.get_mut(id).and_then(|b| b.barge.as_mut()) {
            Some(r) => std::mem::take(&mut r.loads),
            None => return,
        };
        for cargo in loads {
            self.deliver(cargo);
        }
    }

    /// [r22-islands] Midnight: the day's barge figures roll over.
    pub(in crate::world) fn daily_barges(&mut self) {
        let st = &mut self.boats.barges;
        st.runs_yesterday = std::mem::take(&mut st.runs_today);
        st.loads_yesterday = std::mem::take(&mut st.loads_today);
        st.hire_yesterday = std::mem::take(&mut st.hire_today);
        st.crew_rides_yesterday = std::mem::take(&mut st.crew_rides_today);
    }

    /// [r22-islands] The works barge serving site `bid` now, if any.
    pub fn site_barge(&self, bid: BuildingId) -> Option<(BoatId, &Boat)> {
        // [r25-flags] Its own barge, or a neighbour's carrying its loads.
        self.boats.boats.iter().filter(|(_, b)| b.barge.as_ref().is_some_and(|r| r.site == bid || r.loads.iter().any(|k| k.to == bid))).min_by_key(|(_, b)| b.barge.as_ref().map_or(9, |r| match r.phase {
            BargePhase::Sailing => 0,
            BargePhase::Unloading => 1,
            BargePhase::Loading => 2,
            BargePhase::Returning => 3,
        }))
    }

    /// [r22-islands] For the site card: how its loads come over the water
    /// ("By works barge from Harbourside Marina: under way to the shore by
    /// ..."), or that they will (no road reaches it); None for a site on
    /// the roads.
    pub fn site_barge_note(&self, bid: BuildingId) -> Option<String> {
        if let Some((_, b)) = self.site_barge(bid) {
            let r = b.barge.as_ref()?;
            let n = r.loads.iter().filter(|k| k.to == bid).count();
            let loads = format!("{n} load{}", if n == 1 { "" } else { "s" });
            let crew = if r.crew > 0 { format!(", {} of the crew aboard", r.crew) } else { String::new() };
            let hhmm = |t: u64| format!("{:02}:{:02}", (t / 60) % 24, t % 60);
            return Some(match r.phase {
                BargePhase::Loading => format!("By works barge from {}: {} loading {loads} there, sails about {}", r.from_name, b.name, hhmm(r.until.max(self.clock.tick))),
                BargePhase::Sailing => format!("By works barge from {}: {} under way with {loads} to {}{crew}", r.from_name, b.name, r.landing.name),
                BargePhase::Unloading => format!("By works barge from {}: {} unloading {loads} at {}, done about {}", r.from_name, b.name, r.landing.name, hhmm(r.until)),
                BargePhase::Returning => format!("By works barge from {}: {} has landed its loads and is on its way back", r.from_name, b.name),
            });
        }
        self.buildings.get(bid)?.construction.as_ref()?;
        if !self.site_off_the_roads(bid) || self.island_supplied(bid) {
            return None;
        }
        let l = self.barge_landing(bid)?;
        Some(format!("No road here: its loads come by works barge to {} from the nearest quay the lorries reach (dearer, and only by day)", l.name))
    }

    /// [r22-islands] For probes: the works barges out and the day's runs.
    pub fn barge_summary(&self) -> String {
        let st = &self.boats.barges;
        let out: Vec<String> = self.boats.boats.values().filter_map(|b| b.barge.as_ref().map(|r| format!("{} {} {}->{} ({} loads)", b.name, r.phase.key(), r.from_name, self.buildings.get(r.site).map_or("?".into(), |x| x.name.clone()), r.loads.len()))).collect();
        format!("barges: runs today {} (yesterday {}, all {}), loads today {} (all {}), hire today {:.0} (all {:.0}); lorries on the road to a quay {}; crew rides today {} (yesterday {}, all {}), riding now {}; out: [{}]", st.runs_today, st.runs_yesterday, st.runs_total, st.loads_today, st.loads_total, st.hire_today, st.hire_total, self.boats.barge_feeders.len(), st.crew_rides_today, st.crew_rides_yesterday, st.crew_rides_total, self.boats.crew_rides.iter().filter(|r| r.until > 0).count(), out.join("; "))
    }
}

/// [r31-faraway] A barge run's hire split between the sites it carries
/// for, by their loads, in the order their first load came aboard (the
/// calling site pays all of it when nothing is aboard). The shares add up
/// to `hire`.
pub(crate) fn hire_shares(caller: BuildingId, loads: &[Cargo], hire: f32) -> Vec<(BuildingId, f32)> {
    let mut count: Vec<(BuildingId, usize)> = Vec::new();
    for k in loads {
        match count.iter_mut().find(|(s, _)| *s == k.to) {
            Some(e) => e.1 += 1,
            None => count.push((k.to, 1)),
        }
    }
    if count.is_empty() {
        return vec![(caller, hire)];
    }
    let total = loads.len() as f32;
    let mut out: Vec<(BuildingId, f32)> = count.iter().map(|&(s, n)| (s, hire * n as f32 / total)).collect();
    // The last takes what rounding left, so the hire is paid in full.
    let paid: f32 = out[..out.len() - 1].iter().map(|(_, v)| v).sum();
    if let Some(last) = out.last_mut() {
        last.1 = hire - paid;
    }
    out
}
