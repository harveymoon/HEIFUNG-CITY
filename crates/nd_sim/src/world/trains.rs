//! Rail: stations and yards, rail links, trains and their passengers
//! and freight. Shared with buses: `walk_to_transit`, `board_waiting`.

use super::*;

impl World {
    /// Stations and yards that run: connected both ways and standing.
    pub(super) fn facilities(&self, kind: RailFacility) -> Vec<BuildingId> {
        self.buildings.iter().filter(|(_, b)| b.rail.as_ref().is_some_and(|l| l.kind == kind && l.works()) && !b.is_derelict() && b.operating()).map(|(id, _)| id).collect()
    }

    /// Recompute the working station and yard lists. Called when links,
    /// rail buildings or conditions change; everything else reads the lists.
    pub(super) fn refresh_facility_cache(&mut self) {
        // [subway] A Central Station is a passenger station too.
        self.stations = self.facilities(RailFacility::Station);
        self.stations.extend(self.facilities(RailFacility::Central));
        self.yards = self.facilities(RailFacility::FreightYard);
        // [dock-access] Rail-only stations: on the railway, not yet on the roads.
        self.halts = self
            .buildings
            .iter()
            .filter(|(_, b)| b.rail.as_ref().is_some_and(|l| l.kind.is_passenger() && l.rail_connected && !l.works()) && !b.is_derelict() && b.operating())
            .map(|(id, _)| id)
            .collect();
        // [r41-rail] (second pass) The island stations' bent near tracks,
        // for the trains and the street mesh.
        let bends: Vec<rail::TrackBend> = self.buildings.values().filter_map(|b| b.rail.as_ref()).filter(|l| l.rail_connected).filter_map(|l| l.island_bend(&self.roads)).collect();
        if self.roads.rail_bends != bends {
            self.roads.rail_bends = bends;
            // [r41-rail] (fix pass) The street mesh draws the bent tracks:
            // it is redrawn on a new version (a load draws it all anyway).
            if !self.parcel_cut.loading {
                self.roads.version += 1;
            }
        }
        // [r41-rail] (second pass) The rides the passenger service runs.
        let stations: Vec<BuildingId> = self.stations.iter().chain(self.halts.iter()).copied().collect();
        self.rail.runs = [false, true].map(|west| self.passenger_run(&stations, west));
    }

    /// [r41-rail] (second pass) The stations a passenger train from the
    /// west end (`westbound` false) or the east end would call at, in
    /// order: none when no such train can be sent (no route, or one it
    /// cannot reverse on).
    pub(super) fn passenger_run(&self, stations: &[BuildingId], westbound: bool) -> Vec<BuildingId> {
        if stations.len() < 2 {
            return Vec::new();
        }
        let Some((nodes, poly, stops)) = self.plan_train_route(stations, westbound) else { return Vec::new() };
        let length = rail::LOCO_LEN + 4.0 * (rail::COACH_LEN + rail::COUPLING);
        let (centre, _, stops, _, _) = self.extend_for_reversals(poly, nodes, stops, length + 15.0);
        if !rail::folds_retrace(&centre, length) {
            return Vec::new();
        }
        stops.into_iter().map(|(b, _)| b).collect()
    }

    pub(super) fn nearest_yard(&self, to: BuildingId) -> Option<BuildingId> {
        self.nearest_by_entrance(to, self.yards.iter().copied())
    }

    /// [review] Of `ids`, the building whose entrance is nearest `to`'s
    /// (the first of equals, in the order given).
    pub(super) fn nearest_by_entrance(&self, to: BuildingId, ids: impl IntoIterator<Item = BuildingId>) -> Option<BuildingId> {
        let p = self.building_entrance(to)?;
        ids.into_iter().filter_map(|y| self.building_entrance(y).map(|q| (y, q.distance(p)))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(y, _)| y)
    }

    /// Set down a station or freight yard at `p`: it fuses to track or
    /// street within reach, lays connector stubs for whatever is missing,
    /// and gets a lot and a building of its own. It runs once both stubs
    /// are joined to the networks.
    pub fn place_rail_facility(&mut self, kind: RailFacility, p: Vec2) -> Result<BuildingId, String> {
        let (facility, rail_fused, road_fused) = Facility::plan(kind, p, &self.roads);
        let cost = kind.cost();
        if let Some(why) = self.cannot_pay(kind.label(), cost, &self.buy_outs_under(&facility.footprint())) {
            return Err(why);
        }
        if let Some(why) = self.rail_piece_problem(&facility) {
            return Err(why);
        }
        let fp = facility.footprint();
        let under: Vec<(BuildingId, LotId)> = self
            .buildings
            .iter()
            .filter(|(_, b)| self.lots.get(b.lot).is_some_and(|l| point_in_polygon(l.center, &fp) || polygons_overlap(&fp, &l.polygon)))
            .map(|(id, b)| (id, b.lot))
            .collect();
        for (_, lot) in under {
            self.take_over_lot(lot, kind.label())?;
        }
        self.economy.debit_item(Flow::Construction, cost, Item::Named(kind.label().to_string()));
        let fid = self.facilities.insert(facility.clone());
        // Connector stubs become part of the plan, so they survive rebuilds
        // and roads and track can be snapped onto their ends.
        let had_project = self.project.take();
        if !rail_fused {
            let [a, b] = facility.rail_line();
            self.add_gesture(Gesture::Road { points: vec![a, b], lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
        }
        if !road_fused {
            let [a, b] = facility.road_line();
            self.add_gesture(Gesture::Road { points: vec![a, b], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        }
        // [r19-qa2] Why the stubs' works were refused, if they were: that
        // is the reason given (was "the facility lost its lot").
        let refused = if self.project.is_some() {
            self.implement_own().err()
        } else {
            self.rebuild_from_master();
            None
        };
        self.project = had_project;
        // [w1-roads] One that cannot stand after all is taken back, not left
        // as a building-less facility blocking the ground (and every later
        // station near it as "too close").
        let built = self.facilities[fid].lot.ok_or_else(|| refused.map_or_else(|| "the facility lost its lot".to_string(), |why| format!("its street or rail stub cannot be laid: {why}"))).and_then(|lot_id| self.attach_rail_building(lot_id, kind));
        let id = match built {
            Ok(id) => id,
            Err(e) => {
                self.facilities.remove(fid);
                self.rebuild_from_master();
                // [r19-qa2] Nothing was built: the price goes back (it
                // was kept, 25,000 a refused station on Harvey's save).
                self.economy.credit_item(Flow::Construction, cost, Item::Named(kind.label().to_string()));
                return Err(e);
            }
        };
        self.facilities[fid].building = Some(id);
        self.refresh_rail_links();
        Ok(id)
    }

    /// [r19-port] (Harvey F17: "i built this in the wrong place and I cant
    /// remove it now") Bulldoze a station or freight yard: the facility and
    /// its building go at once and its ground goes back to the plan; its
    /// track and street stubs stay as track and street. Boxes stacked there
    /// go to the nearest other depot; trains skip the stop (they drop stops
    /// whose building is gone).
    pub(in crate::world) fn bulldoze_rail_facility(&mut self, bid: BuildingId) -> Result<String, String> {
        let b = self.buildings.get(bid).ok_or("no such building")?;
        let name = b.name.clone();
        let metro = b.metro || b.rail.as_ref().is_some_and(|l| l.kind == RailFacility::Central);
        let near = self.building_lot(bid).map(|l| l.center).unwrap_or_default();
        let fids: Vec<FacilityId> = self.facilities.iter().filter(|(_, f)| f.building == Some(bid)).map(|(id, _)| id).collect();
        // Its boxes: off to another depot (or out of town when there is none).
        let stacked: Vec<crate::containers::BoxId> = self.containers.boxes.iter().filter(|(_, r)| r.at.stack() == Some(bid) || r.at == crate::containers::Where::Lifting(bid)).map(|(id, _)| id).collect();
        for id in fids {
            self.facilities.remove(id);
        }
        self.demolish(bid);
        for id in stacked {
            self.box_to_storage(id, near);
        }
        let had_project = self.project.take();
        self.rebuild_from_master();
        self.project = had_project;
        self.refresh_rail_links();
        if metro {
            self.subway.version += 1;
        }
        self.events.push(SimEvent::LotsChanged);
        Ok(format!("{name} bulldozed"))
    }

    /// Why a station or yard planned as `facility` cannot go where it is
    /// (`place_rail_facility` and the Build tool's verdict share this).
    /// Everything that grew under the footprint is bought out; another
    /// civic structure there stops the placement. No road is needed.
    pub fn rail_piece_problem(&self, facility: &Facility) -> Option<String> {
        let kind = facility.kind;
        let fp = facility.footprint();
        if let Some(b) = self.buildings.values().filter(|b| self.lots.get(b.lot).is_some_and(|l| point_in_polygon(l.center, &fp) || polygons_overlap(&fp, &l.polygon))).find(|b| Self::is_civic_structure(b)) {
            return Some(format!("{} stands there; bulldoze it first", b.name));
        }
        // [w1-roads] Nothing over a road (its own track runs through it).
        if let Some(why) = self.road_under(crate::world::over_roads::Footprint::Area(&fp), kind.label(), false) {
            return Some(why);
        }
        // [subway] The Central Station is the one grand terminus.
        if kind == RailFacility::Central && self.buildings.values().any(|b| b.rail.as_ref().is_some_and(|l| l.kind == RailFacility::Central)) {
            return Some("the city has its Central Station already".into());
        }
        let spacing = |k: RailFacility| Facility::size(k).0 * 0.5;
        if self.facilities.values().any(|f| f.center.distance(facility.center) < (spacing(kind) + spacing(f.kind)) * 0.9) {
            return Some("too close to another station or yard".into());
        }
        None
    }

    /// The lot a facility stands on: its footprint (less what a street
    /// widened along it took), fronting the nearest street (normally its own
    /// stub). `None` when the city has no street
    /// at all: a lot needs a frontage, and inventing one on the railway
    /// trunk put stations' entrances a kilometre away.
    pub(super) fn facility_lot(&self, fid: FacilityId) -> Option<Lot> {
        let f = &self.facilities[fid];
        let corners = crate::zoning::beside_the_streets(f.corners(), &self.roads);
        let front_mid = f.front_mid();
        let probe = front_mid - f.inward() * rail::ROAD_GAP;
        let (front_segment, front_t, q) = self.roads.nearest_street(probe)?;
        let car_point = self.roads.curb_toward(front_segment, q, probe);
        Some(Lot {
            zone: ZoneId::default(),
            land_use: if f.kind.is_passenger() { LandUse::Civic } else { LandUse::Industrial },
            polygon: corners.to_vec(),
            corners,
            front_edge: [corners[0], corners[1]],
            center: f.center,
            front_dir: -f.inward(),
            front_segment,
            front_t,
            access_node: self.roads.nearest_endpoint(front_segment, front_t),
            // Left empty: the rebuild matches the old lot's building onto it.
            building: None,
            landlocked: false,
            footfall_today: 0,
            footfall_hour: 0,
            car_segment: Some(front_segment),
            car_point,
            park: None,
            shore: Default::default(),
        })
    }

    /// Recompute whether each station and yard reaches the railway and the
    /// city's roads.
    pub(super) fn refresh_rail_links(&mut self) {
        // The railway proper is reached when a trunk end is: a facility's
        // own stub has ends too, and they do not count. The roads are
        // reached when the facility's street shares a component with a
        // zoned lot's street: there is a city at the other end of it.
        let trunk_ends: Vec<NodeId> = self.roads.rail_leaf_nodes().into_iter().filter(|&n| self.on_trunk(self.roads.node(n).pos)).collect();
        // [dock-access] Or reaches off the map (the highway, a road out).
        let (city_walk, city) = (self.city_walks(|_| true), self.drive_networks());
        // [QA11] (r19-fix5) And the network the builders and lorries use
        // (`supply_networks`, from the city's ways in): a street pocket cut
        // off from the city's roads holds zoned lots too, but no truck gets
        // there, so a station on it is not on the roads (nor reached on
        // foot unless a path joins it to the city). An island the ferries
        // serve is supplied over the water and keeps the old rule; so does
        // a city with no way in by road.
        let leaves = self.city_leaves();
        let supply: std::collections::HashSet<u32> = leaves.iter().filter_map(|&n| self.drive_component(n)).collect();
        let supply_walk = self.city_walks(|l| self.drive_component(l.access_node).is_some_and(|c| supply.contains(&c)));
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| b.rail.is_some()).map(|(id, _)| id).collect();
        for id in ids {
            // The track beside the facility may have been split, re-laid or
            // removed, and segment ids are renumbered by every rebuild, so
            // find it afresh before asking whether it reaches the trunk.
            let lot_poly = self.lots.get(self.buildings[id].lot).map(|l| (l.polygon.clone(), l.center, l.front_edge));
            let kind = self.buildings[id].rail.as_ref().expect("filtered to rail").kind;
            let length = kind.platform_length();
            // [r41-rail] (fix pass) A yard's too: its loading track runs on
            // past its lot over clear ground only.
            let others = match &lot_poly {
                Some((_, c, _)) => self.lots_round(self.buildings[id].lot, *c, kind),
                None => Vec::new(),
            };
            let others: Vec<&[Vec2]> = others.iter().map(|p| p.as_slice()).collect();
            let fresh = lot_poly.and_then(|(poly, center, front)| RailLink::beside(&self.roads, &poly, center, front, kind, length, &others));
            let segment = fresh.as_ref().map(|f| f.segment).or_else(|| {
                let old = self.buildings[id].rail.as_ref().expect("filtered to rail").segment;
                self.roads.try_segment(old).filter(|s| s.is_rail()).map(|_| old)
            });
            let rail_ok = segment.is_some_and(|sid| {
                let node = self.roads.segment(sid).a;
                trunk_ends.iter().any(|&l| self.roads.rail_path(node, l).is_some_and(|p| p.len() > 1))
            });
            let node = self.lots.get(self.buildings[id].lot).map(|l| l.access_node);
            let ferried = supply.is_empty() || self.island_supplied(id);
            let road_ok = node.and_then(|n| self.drive_component(n)).is_some_and(|c| city.contains(&c) && (ferried || supply.contains(&c)));
            // [sweep-sim] On foot: a path to the street stub will do for passengers.
            let walk_ok = self.walks_to_city(self.buildings[id].lot, if ferried { &city_walk } else { &supply_walk });
            if let Some(mut fresh) = fresh {
                fresh.rail_connected = rail_ok;
                fresh.road_connected = road_ok;
                fresh.walk_connected = walk_ok;
                self.buildings[id].rail = Some(fresh);
            } else {
                let link = self.buildings[id].rail.as_mut().expect("filtered to rail");
                link.rail_connected = rail_ok;
                link.road_connected = road_ok;
                link.walk_connected = walk_ok;
            }
        }
        let had_yards = !self.yards.is_empty();
        self.refresh_facility_cache();
        // The freight timetable starts when the first yard opens; otherwise
        // the stranded-goods drain would see "no train for two headways"
        // before the first one has had its chance.
        if !had_yards && !self.yards.is_empty() {
            self.rail.last_freight_tick = self.clock.tick;
        }
    }

    /// [sc-street] Outlines of the lots (other than `own`) within reach of
    /// the platform of a `kind` centered near `center`: what a station's
    /// platform must not run onto (`RailLink::beside`), and [r41-rail] (fix
    /// pass) a yard's loading track (`yard_room`: up to its full length,
    /// past either end of the lot).
    fn lots_round(&self, own: LotId, center: Vec2, kind: RailFacility) -> Vec<Vec<Vec2>> {
        let reach = kind.platform_length() + if kind == RailFacility::FreightYard { rail::YARD_TRACK_NEED } else { 80.0 };
        self.lots.iter().filter(|(id, l)| *id != own && l.center.distance(center) <= reach && l.polygon.len() >= 3).map(|(_, l)| l.polygon.clone()).collect()
    }

    /// The building on a facility's lot.
    pub(super) fn attach_rail_building(&mut self, lot_id: LotId, kind: RailFacility) -> Result<BuildingId, String> {
        let lot = self.lots.get(lot_id).ok_or("no such lot")?;
        let (jobs, length) = (kind.jobs(), kind.platform_length());
        let others = self.lots_round(lot_id, lot.center, kind);
        let others: Vec<&[Vec2]> = others.iter().map(|p| p.as_slice()).collect();
        let link = RailLink::beside(&self.roads, &lot.polygon, lot.center, lot.front_edge, kind, length, &others).ok_or("the track stub did not get laid")?;
        let name = match kind {
            RailFacility::Station => format!("{} Station", station_word(names::building_name(&mut self.rng, LandUse::Civic).split(' ').next().unwrap_or("Central"))),
            RailFacility::FreightYard => format!("Yard {}", self.rng.random_range(1..30)),
            RailFacility::Central => "Central Station".to_string(),
        };
        // [r19-qa2] Two stations of one name ("Ministry Station" twice on
        // Harvey's save): the second gets a number (no new rng draws).
        let name = if kind == RailFacility::Central { name } else { (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|n| !self.buildings.values().any(|b| b.rail.is_some() && &b.name == n)).unwrap_or(name) };
        let parking = match kind {
            RailFacility::Station => 12,
            RailFacility::FreightYard => 4,
            RailFacility::Central => 60,
        };
        // [subway] The Central Station is also a metro station (its
        // platforms under the hall) and a bus terminal (a depot at its
        // front, where buses start and end their day).
        let central = kind == RailFacility::Central;
        let id = self.place_special(lot_id, name, jobs, parking, |b| {
            b.rail = Some(link);
            b.metro = central;
            b.depot = central;
        });
        // [r19-flags] Flag 28: what grew there comes down first (the
        // clearing `place_special` took over), then the station's own site.
        // [r19-civic] It goes up as a building site first.
        self.start_civic_site(id);
        if central {
            self.subway.version += 1;
        }
        Ok(id)
    }

    /// A building the player places finished: one floor, middle tier, no
    /// homes, `jobs` jobs, no business unless `setup` adds one. Plants,
    /// depots, stations, yards and car parks all start here.
    pub(super) fn place_special(&mut self, lot_id: LotId, name: String, jobs: u16, parking: u16, setup: impl FnOnce(&mut Building)) -> BuildingId {
        let lot = &self.lots[lot_id];
        let (lu, value) = (lot.land_use, self.land_value.at(lot.center));
        let seed = self.fresh_seed();
        let mut b = Building::new(lot_id, lu, 1, Tier::Mid, seed, name, self.clock.tick, value);
        b.homes = 0;
        b.jobs = jobs;
        b.put_business(None);
        b.parking_capacity = parking;
        setup(&mut b);
        // [free-placement] The city's own building: its ground leaves the
        // zone (a station's or dock's own lot is in none and stays as it is).
        // The building keeps its own use for demand, wages and venues
        // (`city_use`), whatever zone the ground was in.
        if Self::is_civic_structure(&b) && self.zones.contains_key(self.lots[lot_id].zone) {
            self.take_for_city(lot_id);
            if let Some(own) = Self::city_use(&b) {
                b.land_use = own;
            }
        }
        // What the city took the lot over from is cleared first.
        b.demolition = self.take_clearing(lot_id);
        let id = self.buildings.insert(b);
        self.lots[lot_id].building = Some(id);
        self.events.push(SimEvent::BuildingBuilt(id));
        id
    }

    /// Stations within reach of both ends of a long walk: (board, alight,
    /// where to walk to).
    pub(super) fn plan_rail_trip(&self, from: Vec2, to: Vec2) -> Option<(BuildingId, BuildingId, Vec2)> {
        if from.distance(to) < rail::RAIL_TRIP_MIN {
            return None;
        }
        // [subway] Each station draws from its own reach: a Central Station
        // from further than a halt.
        let stations: Vec<(BuildingId, Vec2, f32)> = self.stations.iter().copied().filter_map(|s| self.building_entrance(s).map(|p| (s, p, self.buildings[s].rail.as_ref().map_or(rail::RAIL_REACH, |l| l.kind.reach())))).collect();
        if stations.len() < 2 {
            return None;
        }
        // [r42-hkbugs] Further to one for a trip too long to walk.
        let far = self.station_reach_for(from, to);
        let near = |p: Vec2| stations.iter().map(|(id, q, r)| (*id, *q, q.distance(p), r.max(far))).filter(|(_, _, d, r)| *d <= *r).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(id, q, d, _)| (id, q, d));
        let (a, pa, da) = near(from)?;
        let (b, _, db) = near(to)?;
        if a == b || da + db + 200.0 > from.distance(to) {
            return None;
        }
        // [r41-rail] Trains run both ways (`step_rail`): a ride back to a
        // station behind this one is planned too, and the rider boards the
        // train going their way (`train_arrived`). [r41-rail] (second pass)
        // Only a ride a train runs: nobody waits for a train that never
        // comes.
        self.rail.serves(a, b).then_some((a, b, pa))
    }

    /// Walk to a stop or station and wait there for the ride. `count` says
    /// whether this is the start of a journey (its footfall is noted) or
    /// the continuation of one. [r40-people] False when the stop is over
    /// open water from here (`walk_path`): the trip takes the next way.
    pub(super) fn walk_to_transit(&mut self, id: CitizenId, stop: Vec2, leg: TransitLeg, target: BuildingId, purpose: Purpose, count: bool) -> bool {
        crate::prof_scope!("walk_to_transit");
        let exit_pos = self.leave_building(id);
        let start = exit_pos.unwrap_or(self.citizens[id].pos);
        // [r40-people] Not straight over open water to the stop.
        let Some((path, nodes)) = self.walk_path(id, start, stop) else {
            self.cut_off_by_water(id, start);
            return false;
        };
        if count {
            self.note_footfall(id, &nodes);
        } else {
            self.add_footfall(id, &nodes);
        }
        let tick = self.clock.tick;
        let c = &mut self.citizens[id];
        if let Some(p) = exit_pos {
            c.pos = p;
            c.prev_pos = p;
        }
        c.mode = TravelMode::Walk;
        c.transit = Some(TransitTrip { leg, target, purpose, since: tick, bike: false });
        c.activity = Activity::Traveling { to: Some(target), purpose: Purpose::ToStop, path, idx: 0 };
        true
    }

    /// [bike-racks] A cyclist taking the bus with their bike: ride to the
    /// stop along the streets (or wheel it along the pavement when there is
    /// no way by road), and wait there for a bus with a free place on its
    /// rack.
    /// [r40-people] False when the stop is over open water from here.
    pub(super) fn ride_to_bus_stop(&mut self, id: CitizenId, stop: Vec2, leg: TransitLeg, target: BuildingId, purpose: Purpose, count: bool) -> bool {
        let from_node = self.origin_for(id).map(|o| o.2);
        let to_node = self.roads.nearest_where(stop, |s| s.is_street() && !s.fronts_nothing()).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t));
        let streets = from_node.zip(to_node).and_then(|(a, b)| self.roads.foot_path(a, b));
        if !self.walk_to_transit(id, stop, leg, target, purpose, count) {
            return false;
        }
        let tick = self.clock.tick;
        if let Some(t) = self.citizens[id].transit.as_mut() {
            t.bike = true;
        }
        let Some(nodes) = streets.filter(|n| n.len() >= 2) else { return true };
        let Some(path) = self.street_path(&nodes, TravelMode::Bike, self.citizens[id].pos, stop) else { return true };
        let c = &mut self.citizens[id];
        c.mode = TravelMode::Bike;
        c.activity = Activity::Traveling { to: Some(target), purpose: Purpose::ToStop, path, idx: 0 };
        c.transit = Some(TransitTrip { leg, target, purpose, since: tick, bike: true });
        true
    }

    /// [train-inspect] What a freight train carries: the imports loaded
    /// onto it at the edge of the map (they come off at their yards as it
    /// calls), the exports it has picked up, and the exports waiting at the
    /// yards ahead. Loads bound for a cargo hub name the business that
    /// ordered them. `None` for a passenger train or no such train.
    pub fn freight_manifest(&self, id: TrainId) -> Option<rail::FreightManifest> {
        let t = self.rail.trains.get(id).filter(|t| t.kind == TrainKind::Freight)?;
        let mut m = rail::FreightManifest { exports_aboard: t.exports, unloaded: t.unloaded, wagons: t.cars, capacity: t.freight_capacity(), aboard: t.freight_aboard(), ..Default::default() };
        // Hub orders already matched to a load, so two equal loads name two orders.
        let mut used: Vec<(BuildingId, usize)> = Vec::new();
        for c in &t.cargo {
            let (buyer, hub) = match self.cargo_hubs.hubs.get(&c.to) {
                Some(h) => {
                    let found = h.inbound.iter().enumerate().find(|(i, l)| l.via == crate::cargo_hub::Via::Rail && l.resource == c.resource && (l.amount - c.amount).abs() < 0.01 && !used.contains(&(c.to, *i)));
                    match found {
                        Some((i, l)) => {
                            used.push((c.to, i));
                            (l.buyer, Some(c.to))
                        }
                        None => (c.to, Some(c.to)),
                    }
                }
                None => (c.to, None),
            };
            m.loads.push(rail::FreightLoad { resource: c.resource, amount: c.amount, price: c.price, yard: c.from, buyer, hub });
        }
        let ahead = t.calls_ahead(rail::DWELL_SECONDS, self.config.traffic_seconds_per_tick, |b| self.buildings.contains_key(b));
        for call in ahead {
            let Some(yard) = self.buildings.get(call.stop) else { continue };
            if yard.rail_outbound > 0.0 {
                m.exports_to_collect.push((call.stop, yard.rail_outbound));
            }
        }
        Some(m)
    }

    /// The route a train takes from the west end of the line to the east
    /// (`westbound`: [r41-rail] from the east end to the west), calling at
    /// each facility in turn, and where along it each one lies.
    pub(super) fn plan_train_route(&self, facilities: &[BuildingId], westbound: bool) -> Option<(Vec<NodeId>, Vec<Vec2>, Vec<(BuildingId, f32)>)> {
        // [r40-people] West to east, or the mirror: the line's ends and its
        // calls in the order of a train running that way.
        let x = |p: Vec2| if westbound { -p.x } else { p.x };
        let leaves = self.roads.rail_leaf_nodes();
        let entry = leaves.iter().copied().min_by(|a, b| x(self.roads.node(*a).pos).total_cmp(&x(self.roads.node(*b).pos)))?;
        let exit = leaves.iter().copied().max_by(|a, b| x(self.roads.node(*a).pos).total_cmp(&x(self.roads.node(*b).pos))).unwrap_or(entry);
        // [r41-rail] (third pass) Calls on a single-track branch only for
        // trains from the west end (`on_single_branch`).
        let mut order: Vec<(BuildingId, SegmentId, Vec2)> = facilities
            .iter()
            .filter_map(|&f| self.buildings.get(f)?.rail.as_ref().map(|l| (f, l.segment, l.centre())))
            .filter(|(_, s, _)| self.roads.try_segment(*s).is_some_and(|s| s.alive && s.is_rail()))
            .filter(|(_, s, _)| !westbound || !self.on_single_branch(*s))
            .collect();
        order.sort_by(|a, b| x(a.2).total_cmp(&x(b.2)));
        // Points the train drives through: node positions, plus the platform
        // of the last call, where a train on a dead-end spur turns round
        // instead of running on to the end of the track.
        let mut poly: Vec<Vec2> = vec![self.roads.node(entry).pos];
        let mut nodes = vec![entry];
        let mut cur = entry;
        let push_path = |poly: &mut Vec<Vec2>, nodes: &mut Vec<NodeId>, path: Vec<NodeId>, roads: &RoadNetwork| {
            for n in path.into_iter().skip(1) {
                let p = roads.node(n).pos;
                if poly.last().is_none_or(|q: &Vec2| q.distance(p) > 0.1) {
                    poly.push(p);
                }
                nodes.push(n);
            }
        };
        let last = order.len().saturating_sub(1);
        for (i, (_, seg, centre)) in order.iter().enumerate() {
            let s = self.roads.segment(*seg);
            let pa = self.roads.node(s.a).pos;
            let pb = self.roads.node(s.b).pos;
            let here = self.roads.node(cur).pos;
            let (first, second) = if here.distance(pa) <= here.distance(pb) { (s.a, s.b) } else { (s.b, s.a) };
            if let Some(path) = self.roads.rail_path(cur, first) {
                push_path(&mut poly, &mut nodes, path, &self.roads);
                cur = first;
            }
            let (_, on_track) = crate::roads::project_on_segment(*centre, pa, pb);
            let spur_end = self.roads.neighbors(second).count() <= 1;
            if i == last && spur_end {
                // Run to the platform and come back the same way. [r4]
                // (K33) Into it, to its far end (short of the buffers), so
                // the train stands along the platform, not short of it.
                let pf = self.roads.node(first).pos;
                let ps = self.roads.node(second).pos;
                let into = (ps - pf).normalize_or_zero();
                let half = order[i].0;
                let half = self.buildings.get(half).and_then(|b| b.rail.as_ref()).map_or(0.0, |l| l.stand_length() * 0.5);
                let room = (ps - on_track).dot(into) - 4.0;
                poly.push(on_track + into * half.min(room).max(0.0));
            } else if let Some(path) = self.roads.rail_path(cur, second) {
                push_path(&mut poly, &mut nodes, path, &self.roads);
                cur = second;
            }
        }
        let home = if exit != cur { exit } else { entry };
        if let Some(path) = self.roads.rail_path(cur, home) {
            let first_back = self.roads.node(cur).pos;
            if poly.last().is_none_or(|q: &Vec2| q.distance(first_back) > 0.1) {
                poly.push(first_back);
            }
            push_path(&mut poly, &mut nodes, path, &self.roads);
        }
        if poly.len() < 2 {
            return None;
        }
        // [r40-people] Each call where the train passes it after the one
        // before: on a line that ends in a spur the route runs out and back
        // over the same track, and a call on the way back was put where the
        // train passed it on the way out. (One the route reaches out of
        // that order: where it passes nearest.)
        let mut stops: Vec<(BuildingId, f32)> = Vec::new();
        let total = crate::geom::path_length(&poly);
        let mut after = 0.0;
        for (f, _, c) in &order {
            match rail::project_on_poly_within(&poly, *c, after, total) {
                Some((s, d)) if d < 8.0 => {
                    stops.push((*f, s));
                    after = s;
                }
                _ => stops.extend(rail::project_on_poly(&poly, *c).filter(|&(_, d)| d < 8.0).map(|(s, _)| (*f, s))),
            }
        }
        stops.sort_by(|a, b| a.1.total_cmp(&b.1));
        Some((nodes, poly, stops))
    }

    /// [r41-rail] On the main line: the trunk, or double track laid off
    /// its own line (trains each way pass there; it is no branch).
    pub(super) fn on_main_line(&self, p: Vec2) -> bool {
        self.on_trunk(p) || self.roads.nearest_rail(p).is_some_and(|(sid, _, q)| q.distance(p) < 1.0 && self.roads.segment(sid).tracks() == 2)
    }

    /// [r41-rail] (third pass) Whether rail piece `sid` is single track off
    /// the main line (a single-track branch or spur: one train in it at a
    /// time). Its stations and yards are served from the west end only, as
    /// they were before double track: with each departure running both ways
    /// a single spur with a halt or a yard got twice the trains it can take
    /// (a visit there is 40 to 45 minutes with its reversals) and trains
    /// stood over an hour at its switch. A busy branch is laid double (the
    /// Road tool's default) to be served both ways.
    pub(super) fn on_single_branch(&self, sid: SegmentId) -> bool {
        let Some(s) = self.roads.try_segment(sid) else { return false };
        s.tracks() == 1 && !self.on_trunk((self.roads.node(s.a).pos + self.roads.node(s.b).pos) * 0.5)
    }

    /// [r41-rail] (second pass) The single-track stretches of the main
    /// line on route `centre` (its center line) (the trunk laid or relaid with one track,
    /// between double stretches): their arcs along it. Stretches with less
    /// double track between them than the longest train and its margins
    /// are one (a train waiting between them would still hold the first).
    pub(super) fn single_stretches(&self, centre: &[Vec2]) -> Vec<(f32, f32)> {
        let mut out: Vec<(f32, f32)> = Vec::new();
        let mut at = 0.0f32;
        for w in centre.windows(2) {
            let len = w[0].distance(w[1]);
            if len > 1.0 && self.on_trunk((w[0] + w[1]) * 0.5) && !rail::leg_is_double(&self.roads, w[0], w[1]) {
                match out.last_mut() {
                    Some(last) if at - last.1 < rail::SINGLE_JOIN => last.1 = at + len,
                    _ => out.push((at, at + len)),
                }
            }
            at += len;
        }
        out
    }

    /// An eastbound train (the tests' way in).
    #[cfg(test)]
    pub(super) fn spawn_train(&mut self, kind: TrainKind, facilities: &[BuildingId]) -> bool {
        self.spawn_train_way(kind, facilities, false)
    }

    /// A train into town from the west end of the line, or [r41-rail] from
    /// the east (`westbound`), on its own track of a double line.
    pub(super) fn spawn_train_way(&mut self, kind: TrainKind, facilities: &[BuildingId], westbound: bool) -> bool {
        let Some((nodes, poly, stops)) = self.plan_train_route(facilities, westbound) else { return false };
        if stops.is_empty() {
            return false;
        }
        // [r41-rail] (second pass) Not onto a train still waiting to come
        // on at the same end (for a single stretch it starts on).
        if self.rail.trains.values().any(|o| o.entering() && o.poly.first().zip(poly.first()).is_some_and(|(a, b)| a.distance(*b) < 5.0)) {
            return false;
        }
        // [freight] A freight train is made up at the edge of the map: the
        // orders for the yards it calls at are loaded, oldest first, and it
        // gets wagons for them and for the exports waiting on its way.
        let mut cargo: Vec<Cargo> = Vec::new();
        // [r41-rail] (second pass) A freight train calling at a yard runs
        // through its loading track (`RailLink::loading_track`).
        let yard_tracks: Vec<(BuildingId, Vec<Vec2>, f32)> = if kind == TrainKind::Freight {
            stops.iter().filter_map(|&(b, _)| self.buildings.get(b).and_then(|x| x.rail.as_ref().zip(self.lots.get(x.lot))).and_then(|(l, lot)| Some((b, l.loading_track(&lot.polygon)?, l.loading_room(&lot.polygon)?)))).collect()
        } else {
            Vec::new()
        };
        let (cars, speed) = match kind {
            TrainKind::Passenger => (4, rail::PASSENGER_SPEED),
            TrainKind::Freight => {
                let yards: Vec<BuildingId> = stops.iter().map(|s| s.0).collect();
                let imports: f32 = self.rail.orders.iter().filter(|o| yards.contains(&o.cargo.from)).map(|o| o.cargo.amount).sum();
                let exports: f32 = yards.iter().filter_map(|y| self.buildings.get(*y)).map(|b| b.rail_outbound).sum();
                // [r41-rail] (fix pass) No longer than the shortest loading
                // track it calls at (most run on past their lots and take
                // the longest train): a train too long for it stood with its
                // tail on the running line for its whole call.
                // Only where it runs through the loading track: not where
                // its route turns by the yard (a dead-end spur's yard, where
                // it stands on the spur's own track as before).
                let folds = rail::fold_points(&poly);
                let through = |pts: &[Vec2]| {
                    let c: Vec<Option<f32>> = [pts[0], pts[pts.len() - 1]].iter().map(|e| rail::project_on_poly(&poly, *e).filter(|q| q.1 < rail::TRACK_OFFSET + 1.0).map(|q| q.0)).collect();
                    match (c[0], c[1]) {
                        (Some(a), Some(b)) => !folds.iter().any(|&f| f > a.min(b) - rail::TRACK_BLEND && f < a.max(b) + rail::TRACK_BLEND),
                        _ => false,
                    }
                };
                let fit = yard_tracks.iter().filter(|y| y.1.len() >= 2 && through(&y.1)).map(|y| ((y.2 - rail::LOCO_LEN) / (rail::WAGON_LEN + rail::COUPLING)).floor().max(1.0) as u8).min().unwrap_or(rail::MAX_WAGONS);
                (rail::wagons_for(imports.max(exports)).min(fit), rail::FREIGHT_SPEED)
            }
        };
        // [r23-trains] Where the route doubles back at a switch, it runs on
        // past it until the train is clear, and reverses there.
        let length = rail::LOCO_LEN + cars as f32 * (match kind { TrainKind::Passenger => rail::COACH_LEN, TrainKind::Freight => rail::WAGON_LEN } + rail::COUPLING);
        let (centre, nodes, stops, shunt_pts, shunts) = self.extend_for_reversals(poly, nodes, stops, length + 15.0);
        // [r23-trains] A reversal that does not retrace the track (a sharp
        // switch between two branches, with no room to run on past it)
        // would jump the train across: that route is refused, counted, and
        // the goods wait (or go by road, `ORDER_GIVE_UP`).
        if !rail::folds_retrace(&centre, length) {
            self.rail.stats.routes_refused += 1;
            return false;
        }
        // Where the route leaves the trunk and where it is back on it.
        // The hold point is the last trunk point before the track leaves
        // the trunk (the switch); the branch is clear again once the train
        // is back on a trunk point.
        // [r41-rail] (review) Double track off the main line that this
        // route runs twice, in and back out (a double spur to a dead-end
        // yard, the tool's default), is a branch too: a train comes back
        // out on the track it went in on, so another must not be on it.
        let mut visits: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
        for (i, p) in centre.iter().enumerate() {
            if !shunt_pts.contains(&i) && (i == 0 || centre[i - 1] != *p) {
                *visits.entry((p.x.to_bits(), p.y.to_bits())).or_insert(0) += 1;
            }
        }
        let twice = |p: Vec2| visits.get(&(p.x.to_bits(), p.y.to_bits())).is_some_and(|&n| n >= 2);
        let main_line = |p: Vec2| self.on_trunk(p) || (self.on_main_line(p) && !twice(p));
        let mut branch: Option<(f32, f32)> = None;
        let mut acc = 0.0;
        let mut prev_acc = 0.0;
        let mut off = false;
        for (i, p) in centre.iter().enumerate() {
            if i > 0 {
                acc += centre[i - 1].distance(*p);
            }
            // [r23-trains] A shunt past a switch holds the trunk there: it
            // counts as part of the branch, and the switch hold is a shunt's
            // length short of the switch, so a train waiting there is clear
            // of a shunt out of the branch.
            let on_trunk = main_line(*p) && !shunt_pts.contains(&i);
            if !on_trunk && !off {
                off = true;
                branch = Some(match branch {
                    None => ((prev_acc - 12.0f32).max(0.0), acc + 12.0),
                    Some((a, _)) => (a, acc + 12.0),
                });
            } else if !on_trunk {
                if let Some((a, _)) = branch {
                    branch = Some((a, acc + 12.0));
                }
            } else if off {
                off = false;
                if let Some((a, _)) = branch {
                    branch = Some((a, acc + 12.0));
                }
            }
            prev_acc = acc;
        }
        let branch_nodes: Vec<NodeId> = nodes.iter().copied().filter(|n| !main_line(self.roads.node(*n).pos)).collect();
        let double_branch = branch.is_some() && centre.windows(2).filter(|w| !main_line(w[0]) || !main_line(w[1])).all(|w| w[0].distance(w[1]) < 1.0 || rail::leg_is_double(&self.roads, w[0], w[1]));
        // [r41-rail] Onto the tracks it runs on: its own track of a double
        // line (a freight train at a yard and a passenger train at a
        // station stand on it too), the near one at a switch, and the
        // crossovers between; every arc found on the line's center is moved
        // onto them.
        let calls: Vec<rail::YardTrack> = stops.iter().filter_map(|&(b, at)| yard_tracks.iter().find(|y| y.0 == b).map(|y| rail::YardTrack { points: y.1.clone(), at })).collect();
        let line = rail::running_line(&self.roads, &centre, &calls);
        // Which yard each loading track it runs through is.
        let yard_of = |pts: &[Vec2]| yard_tracks.iter().find(|y| y.1.first() == pts.first() && y.1.last() == pts.last() || y.1.first() == pts.last() && y.1.last() == pts.first()).map(|y| y.0);
        let turn_yards: Vec<(f32, f32, BuildingId)> = line.yards.iter().filter_map(|(lo, hi, pts)| yard_of(pts).map(|b| (*lo + rail::YARD_STAND_MARGIN, *hi - rail::YARD_STAND_MARGIN, b))).collect();
        // [r41-rail] (second pass) Single stretches of the main line, worked
        // both ways: a train holds the whole stretch for its way before it
        // goes on, waiting on the double track before it (a passing loop).
        let singles_centre = self.single_stretches(&centre);
        let poly = line.poly.clone();
        let stops: Vec<(BuildingId, f32)> = stops.into_iter().map(|(b, s)| (b, line.remap(s))).collect();
        let branch = branch.map(|(a, b)| (line.remap(a), line.remap(b)));
        // [r41-rail] What it must hold alone before it goes: its shunts, and
        // where it crosses over or joins a double line. One hold for
        // stretches that meet.
        let mut ranges: Vec<(f32, f32)> = shunts.iter().map(|sh| (line.remap(sh.from), line.remap(sh.to))).collect();
        let shunt_count = ranges.len();
        ranges.extend(line.fouls.iter().copied());
        // [r41-rail] (review) Where the route leaves the trunk onto double
        // track off it, or comes back: the two lines' tracks cross there
        // (a flat junction), so it holds the junction alone.
        let mut at = 0.0f32;
        for i in 1..centre.len().saturating_sub(1) {
            at += centre[i - 1].distance(centre[i]);
            let (l0, l1) = ((centre[i - 1] + centre[i]) * 0.5, (centre[i] + centre[i + 1]) * 0.5);
            if self.on_trunk(l0) != self.on_trunk(l1) && rail::leg_is_double(&self.roads, centre[i - 1], centre[i]) && rail::leg_is_double(&self.roads, centre[i], centre[i + 1]) {
                let s = line.remap(at);
                ranges.push((s - rail::FOUL_REACH, s + rail::FOUL_REACH));
            }
        }
        let total = rail::path_length(&poly);
        let mut shunts: Vec<rail::Shunt> = rail::merge_ranges(ranges, 5.0).into_iter().map(|(a, b)| rail::Shunt::along(&poly, a.max(0.0), b.min(total))).filter(|sh| sh.to - sh.from > 0.5).collect();
        // [r41-rail] (second pass) Going into a yard's loading track it
        // also holds the loading track: not granted while another train
        // stands there (one train each way calling at the same yard).
        for (inner_lo, inner_hi, _) in &line.yards {
            if let Some(sh) = shunts.iter_mut().find(|sh| (sh.to - inner_lo).abs() < 1.0 || (sh.from <= *inner_lo && sh.to >= *inner_lo)) {
                let more = rail::sub_path(&poly, sh.to, *inner_hi);
                sh.track.extend(more.into_iter().skip(1));
            }
        }
        let mut singles: Vec<rail::Single> = singles_centre
            .into_iter()
            .map(|(a, b)| (line.remap(a).max(0.0), line.remap(b).min(total)))
            .filter(|(a, b)| b - a > 1.0)
            .map(|(a, b)| {
                let claim = rail::Shunt::along(&poly, a, b);
                let dir = (claim.b - claim.a).normalize_or_zero();
                rail::Single { hold: (a - rail::SINGLE_HOLD_GAP).max(0.0), claim, dir, granted: false }
            })
            .collect();
        if kind == TrainKind::Freight {
            let yards: Vec<BuildingId> = stops.iter().map(|s| s.0).collect();
            cargo = rail::fill_wagons(&mut self.rail.orders, &yards, cars as f32 * rail::WAGON_CAPACITY);
        }
        let color = self.rng.random_range(0..8u8);
        // [r4] (K33) Imports in their containers, wagon by wagon.
        let mut boxes = if kind == TrainKind::Freight { rail::box_cargo(&cargo, cars, crate::hash::mix(self.clock.tick, self.rail.stats.freight_trains_today as u64) as u32) } else { Vec::new() };
        // [K34] Each box its own record.
        self.boxes_board_train(&mut boxes);
        let folds = rail::fold_points(&poly);
        // [r41-rail] (third pass) Every place it waits stands its whole body
        // clear of level crossings (`rail::stand_clear_of`): a freight train
        // waiting for Yard 21's way in on dc2_d68 stood over the crossing at
        // (908,-57) up to 24 minutes.
        let crossings: Vec<(f32, f32)> = self.crossings_along(&poly).iter().map(|r| (r.s_in, r.s_out)).collect();
        // [r23-trains] Where it waits for each shunt's track: its head clear
        // of that track, after the reversal before it.
        for sh in shunts.iter_mut() {
            let floor = folds.iter().copied().filter(|&f| f < sh.from - 0.5).fold(0.0f32, f32::max);
            let floor = if floor > 0.0 { floor + length + 1.0 } else { 0.0 };
            let mut at = sh.from - 2.0;
            while at > floor && sh.distance_to(rail::point_along(&poly, at).0) < rail::SHUNT_FOUL {
                at -= 2.0;
            }
            let at = at.max(floor.min(sh.from - 2.0));
            sh.wait = rail::stand_clear_of(&crossings, at, length, floor.min(at));
        }
        // A train for a branch with a shunt holds a shunt's length short of
        // the switch (clear of a train shunting out); it is on the branch
        // only from the switch.
        let hold = if shunt_count == 0 { 0.0 } else { rail::SHUNT_CLEAR + 20.0 };
        // [r41-rail] Off a double line, clear of the crossover and the
        // joining of a train coming out of the branch it waits for.
        let hold = if branch.is_some() && centre.windows(2).any(|w| rail::leg_is_double(&self.roads, w[0], w[1])) { hold.max(rail::TRACK_BLEND + 70.0) } else { hold };
        for sg in singles.iter_mut() {
            sg.hold = rail::stand_clear_of(&crossings, sg.hold, length, 0.0);
        }
        let turn = rail::Turn { folds, shunts, branch_nodes, hold, double_branch, singles, yards: turn_yards, ..Default::default() };
        let mut t = Train { kind, cars, nodes, poly, s: 0.0, prev_s: 0.0, speed, stops, next_stop: 0, dwell: 0.0, passengers: Vec::new(), cargo, color, held: false, branch, exports: 0.0, unloaded: 0.0, v: speed, dwell_total: 0.0, boxes, turn, westbound, queued: 0.0 };
        self.pull_into_calls(&mut t);
        // [r41-rail] (second pass) At a yard's loading track it stands with
        // its tail clear of the way in (so it gives that claim back and the
        // near track is free for the trains behind it while it loads), its
        // head short of the way out where the track is long enough.
        for (lo, hi, _) in &line.yards {
            for stop in t.stops.iter_mut().filter(|st| st.1 > *lo - 1.0 && st.1 < hi + length) {
                stop.1 = (lo + length + rail::YARD_STAND_MARGIN).min(*hi).max(stop.1.min(*hi));
            }
        }
        // [r41-rail] (review) Standing at its branch's hold point the whole
        // train is clear of level crossings: a freight train held there
        // across one kept island_d108's crossing shut 339 s.
        if let Some(h) = t.hold_point() {
            t.turn.hold += h - rail::stand_clear_of(&crossings, h, t.length(), 0.0);
        }
        self.rail.trains.insert(t);
        true
    }

    /// [r23-trains] Where `poly` doubles back at a node of the railway with
    /// a straight way on (a branch left against the way the train goes
    /// next), the route runs on along that straight way for
    /// [`rail::SHUNT_CLEAR`] and back, so the train clears the switch before
    /// it reverses instead of turning round on the spot. Stops are moved
    /// along with the arcs. Returns the new route, its nodes and stops, the
    /// indices of the shunt points in it, and the shunts.
    #[allow(clippy::type_complexity)]
    pub(super) fn extend_for_reversals(&self, poly: Vec<Vec2>, mut nodes: Vec<NodeId>, mut stops: Vec<(BuildingId, f32)>, clear: f32) -> (Vec<Vec2>, Vec<NodeId>, Vec<(BuildingId, f32)>, Vec<usize>, Vec<rail::Shunt>) {
        let mut out: Vec<Vec2> = Vec::with_capacity(poly.len());
        let mut shunt_pts = Vec::new();
        let mut shunts = Vec::new();
        let mut acc_old = 0.0f32;
        let mut added = 0.0f32;
        let mut inserts: Vec<(f32, f32)> = Vec::new();
        let node_at = |p: Vec2| nodes.iter().copied().find(|n| self.roads.node(*n).pos.distance(p) < 0.5);
        let mut new_nodes = Vec::new();
        for i in 0..poly.len() {
            if i > 0 {
                acc_old += poly[i - 1].distance(poly[i]);
            }
            out.push(poly[i]);
            if i == 0 || i + 1 >= poly.len() {
                continue;
            }
            let d_in = (poly[i] - poly[i - 1]).normalize_or_zero();
            let d_out = (poly[i + 1] - poly[i]).normalize_or_zero();
            if d_in.dot(d_out) >= -0.5 {
                continue;
            }
            let Some(mut cur) = node_at(poly[i]) else { continue };
            // Run on along the straightest way for the clearing length.
            let mut dir = d_in;
            let mut pts: Vec<Vec2> = Vec::new();
            let mut len = 0.0f32;
            let mut prev: Option<NodeId> = None;
            while len < clear {
                let here = self.roads.node(cur).pos;
                let next = self
                    .roads
                    .neighbors(cur)
                    .filter(|(n, sid)| Some(*n) != prev && self.roads.segment(*sid).is_rail())
                    .map(|(n, _)| (n, (self.roads.node(n).pos - here).normalize_or_zero()))
                    // Off the switch the way on may leave at the turnout's
                    // angle; after that it runs straight on.
                    .filter(|(_, d)| d.dot(dir) > if prev.is_none() { 0.2 } else { 0.7 })
                    .max_by(|a, b| a.1.dot(dir).total_cmp(&b.1.dot(dir)));
                let Some((n, d)) = next else { break };
                let p = self.roads.node(n).pos;
                let seg = here.distance(p);
                if len + seg >= clear {
                    pts.push(here + d * (clear - len));
                    len = clear;
                } else {
                    pts.push(p);
                    len += seg;
                }
                new_nodes.push(n);
                prev = Some(cur);
                cur = n;
                dir = d;
            }
            // A way on that ends before the train would clear the switch is
            // a dead end: the train reverses where it stands.
            if len < clear - 0.5 {
                new_nodes.truncate(new_nodes.len().saturating_sub(pts.len()));
                continue;
            }
            let a = poly[i];
            let b = *pts.last().unwrap_or(&a);
            let from = acc_old + added;
            for p in pts.iter() {
                shunt_pts.push(out.len());
                out.push(*p);
            }
            for p in pts.iter().rev().skip(1) {
                shunt_pts.push(out.len());
                out.push(*p);
            }
            out.push(a);
            inserts.push((acc_old, 2.0 * len));
            added += 2.0 * len;
            shunts.push(rail::Shunt { from, to: from + 2.0 * len, a, b, track: vec![a, b], wait: from - 2.0 });
        }
        nodes.extend(new_nodes);
        // Stops beyond a shunt move on by its length.
        for st in stops.iter_mut() {
            st.1 += inserts.iter().filter(|(at, _)| st.1 > at + 0.01).map(|(_, l)| l).sum::<f32>();
        }
        (out, nodes, stops, shunt_pts, shunts)
    }

    /// [r4] (K33) Where along its route a train's head comes to a stand at
    /// each call: not with its head at the middle of the platform (a long
    /// freight train stood with its first wagon at the yard and the rest
    /// out on the line, over the street crossing), but drawn up so the
    /// train fills the platform from its far end: its middle at the
    /// platform's middle when it is shorter, its head at the far end when
    /// longer. Never past the end of the route or into the next call.
    pub(super) fn pull_into_calls(&self, t: &mut Train) {
        let total = t.total();
        let len = t.length();
        let n = t.stops.len();
        let crossings = self.crossings_on(t);
        for i in 0..n {
            let (b, s) = t.stops[i];
            let platform = self.buildings.get(b).and_then(|x| x.rail.as_ref()).map_or(0.0, |l| l.stand_length());
            // A spur's end turns the train round where the route doubles
            // back: not beyond that point.
            let mut cap = rail::turn_point_after(&t.poly, s).unwrap_or(total).min(total - 0.5);
            if let Some(&(_, next)) = t.stops.get(i + 1) {
                cap = cap.min(next - 1.0);
            }
            let mut head = (s + len.min(platform) * 0.5).min(cap);
            // (K51) Nor standing over a level crossing while it calls (the
            // street stays shut the whole stand): drawn on until its tail
            // is clear of it, or kept short of it, whichever it can.
            for _ in 0..2 {
                for r in &crossings {
                    if head > r.s_in && head - len < r.s_out {
                        let on = r.s_out + len + 1.0;
                        let short = r.s_in - 1.0;
                        if on <= cap && on - head <= len {
                            head = on;
                        } else if short >= s - platform * 0.5 {
                            head = short;
                        }
                    }
                }
            }
            t.stops[i].1 = head.max(s - platform * 0.5).min(cap.max(s));
        }
    }

    /// [freight] Whether a freight train is due: on the headway when goods
    /// wait (imports out of town, exports on an apron), every two headways
    /// regardless, and an extra one soon after the last when goods were left
    /// behind (more than one train holds, or an order that missed a train).
    pub(super) fn freight_due(&self) -> bool {
        let tick = self.clock.tick;
        let since = tick.saturating_sub(self.rail.last_freight_tick);
        let imports: f32 = self.rail.orders.iter().filter(|o| self.yards.contains(&o.cargo.from)).map(|o| o.cargo.amount).sum();
        let exports: f32 = self.yards.iter().filter_map(|y| self.buildings.get(*y)).map(|b| b.rail_outbound).sum();
        let waiting = imports > 0.0 || exports > 0.0;
        if since >= rail::FREIGHT_HEADWAY && waiting || since >= rail::FREIGHT_HEADWAY * 2 {
            return true;
        }
        let full = rail::MAX_WAGONS as f32 * rail::WAGON_CAPACITY;
        let missed = self.rail.orders.iter().any(|o| self.yards.contains(&o.cargo.from) && tick.saturating_sub(o.since) >= rail::FREIGHT_HEADWAY);
        since >= rail::EXTRA_FREIGHT_GAP && (imports.max(exports) > full || missed)
    }

    /// [freight] A freight train ran off the end of the line with imports
    /// still aboard (its yard was pulled down or shut while it ran): loads
    /// for a yard that still works wait for the next train; the rest come
    /// in by road from the edge of the map.
    fn freight_left_town(&mut self, cargo: Vec<Cargo>) {
        let tick = self.clock.tick;
        for c in cargo {
            if self.yards.contains(&c.from) {
                self.rail.orders.push(rail::RailOrder { cargo: c, since: tick.saturating_sub(rail::FREIGHT_HEADWAY) });
            } else {
                self.dispatch_truck(super::market::TruckOrigin::CityEdge, Cargo { from: BuildingId::default(), ..c }, 6);
            }
        }
    }

    /// Dispatch on the headway, move every train, call at stops.
    pub(super) fn step_rail(&mut self) {
        let tick = self.clock.tick;
        let minute = self.clock.minute_of_day() as u32;
        let seconds = self.config.traffic_seconds_per_tick;
        let queued = self.rail.trains.values().any(|t| t.held && t.hold_point().is_some_and(|h| t.s <= h + 0.5));
        // [r41-rail] (review) Room is checked before every train that sets
        // off: a departure each way and a freight train in the same tick
        // took the railway past MAX_TRAINS (13 out on dc2).
        let room = |w: &World| w.rail.trains.len() < rail::MAX_TRAINS && !queued;
        // [dock-access] Trains call at stations not yet on the roads too
        // (rail to rail); nobody gets on or off there.
        // [r4-timetable] On the passenger timetable: its hours, and the
        // headway of the part of the day it is in.
        // [r41-rail] (Harvey: "most trains have dual tracks for 2
        // directions") Each departure runs both ways, one from each end of
        // the line at once, on its own track; freight trains come in from
        // the west and the east in turn. [r41-rail] (second pass) A single
        // stretch of the main line is worked both ways too: a train holds
        // the whole of it for its way (`Rail::grant_singles`), and the other
        // way waits on the double track before it.
        if room(self) && self.rail.headway_at(minute).is_some_and(|h| tick.saturating_sub(self.rail.last_passenger_tick) >= h) && !(self.stations.is_empty() && self.halts.is_empty()) {
            let stations: Vec<BuildingId> = self.stations.iter().chain(self.halts.iter()).copied().collect();
            for west in [false, true] {
                if room(self) && self.spawn_train_way(TrainKind::Passenger, &stations, west) {
                    self.rail.stats.passenger_trains_today += 1;
                    self.rail.timeline.run(minute / 60, 1);
                }
            }
            self.rail.last_passenger_tick = tick;
        }
        if room(self) && !self.yards.is_empty() && self.freight_due() {
            let yards = self.yards.clone();
            // [r41-rail] (review) West and east in turn; when the way due
            // cannot be run (a westbound route refused), the other way goes,
            // so one refused way never stalls the freight service.
            let west = self.rail.stats.freight_trains_today % 2 == 1;
            if self.spawn_train_way(TrainKind::Freight, &yards, west) || self.spawn_train_way(TrainKind::Freight, &yards, !west) {
                self.rail.stats.freight_trains_today += 1;
            }
            self.rail.last_freight_tick = tick;
        }
        let ids: Vec<TrainId> = self.rail.trains.keys().collect();
        let waited = std::mem::take(&mut self.level_crossings.trains_waiting);
        // [r23-trains] Shunts past a switch hold the track they run on,
        // reserved only while it is clear.
        self.rail.reserve_shunts();
        // [r41-rail] (second pass) And the single stretches of the main line.
        self.rail.grant_singles();
        let shunts = self.rail.active_shunts();
        for id in ids {
            // [r23-trains] Short of another train's reserved shunt (a signal
            // before it), unless already on its track; a train whose next
            // shunt is not yet its own waits clear of that track for it.
            // The trains its own shunt holds it never waits for.
            let mut signal: Option<f32> = None;
            let mut mine: Vec<TrainId> = Vec::new();
            {
                let me = &self.rail.trains[id];
                if let Some(i) = me.next_shunt().filter(|&i| me.turn.reserved != Some(i as u8)) {
                    let sh = &me.turn.shunts[i];
                    if me.s < sh.from - 1.0 {
                        signal = Some(sh.wait.max(me.s.min(sh.from - 2.0)));
                    }
                }
                for (oid, sh) in &shunts {
                    if *oid == id {
                        mine.extend(self.rail.trains.keys().filter(|&o| o != id && self.rail.shunt_hold(o, id, sh).is_some()));
                        continue;
                    }
                    if let Some(at) = self.rail.shunt_hold(id, *oid, sh) {
                        signal = Some(signal.map_or(at, |x: f32| x.min(at)));
                    }
                }
            }
            // [r4] (K50) The clear track ahead, up to the train in front.
            let ahead = self.rail.clear_ahead_except(id, &mine);
            // [rail-crossing] Short of a crossing not yet closed and clear.
            let on_route = self.crossings_on(&self.rail.trains[id]);
            let crossing = self.crossing_hold(id, &on_route);
            let crossings: Vec<(f32, f32)> = on_route.iter().map(|r| (r.s_in, r.s_out)).collect();
            let branch_busy = self.rail.branch_busy_for(id);
            let branch_taken = self.rail.branch_taken_for(id);
            // A stop whose station or yard was pulled down is passed.
            while self.rail.trains[id].next_stop < self.rail.trains[id].stops.len() && !self.buildings.contains_key(self.rail.trains[id].stops[self.rail.trains[id].next_stop].0) {
                self.rail.trains[id].next_stop += 1;
            }
            let arrived = {
                let t = &mut self.rail.trains[id];
                t.prev_s = t.s;
                if t.dwell > 0.0 {
                    t.dwell -= seconds;
                    t.v = 0.0;
                    if t.dwell <= 0.0 {
                        t.next_stop += 1;
                        // [r4] (K33) The crane's work is done: what came off
                        // is in the yard, what went on rides.
                        t.boxes.retain(|b| !matches!(b.lift, rail::Lift::Off(_)));
                        for b in t.boxes.iter_mut() {
                            b.lift = rail::Lift::Aboard;
                        }
                    }
                    continue;
                }
                // [r23-trains] Changing ends at a reversal.
                if t.turn.wait > 0.0 {
                    t.turn.wait -= seconds;
                    t.v = 0.0;
                    continue;
                }
                // [r23-trains] Standing where the route doubles back: the
                // driver changes ends; the train never turns in its length.
                if t.next_fold().is_some_and(|f| t.s >= f - 0.01) {
                    t.reverse_here();
                    continue;
                }
                let target = if t.next_stop < t.stops.len() { t.stops[t.next_stop].1 } else { t.total() };
                // Where it must come to a stand: its next call, the switch
                // while another train is on the branch, and a safe gap
                // behind the train ahead. It brakes for these.
                // Running out of town at the end it does not brake for the
                // map's edge.
                let calling = t.next_stop < t.stops.len();
                let mut limit = if calling { target } else { f32::INFINITY };
                let mut held = false;
                // [r41-rail] (third pass) Held, it stands clear of level
                // crossings (`rail::stand_clear_of`); where it is too close
                // already, at once, or where it was bound if it stands over
                // one now (it runs on clear).
                let (s0, len) = (t.s, t.length());
                let clear = |h: f32| {
                    let c = rail::stand_clear_of(&crossings, h, len, s0);
                    if c > s0 || rail::over_crossing(&crossings, s0, len).is_none() {
                        c
                    } else {
                        h
                    }
                };
                // [r23-trains] It comes to a stand where the route doubles back.
                if let Some(f) = t.next_fold() {
                    limit = limit.min(f);
                }
                if let Some(at) = signal.map(clear) {
                    if at < limit {
                        limit = at;
                        held = true;
                    }
                }
                if let Some(bin) = t.hold_point() {
                    if t.s <= bin + 0.5 && branch_busy {
                        limit = limit.min(bin);
                        held = true;
                    } else if let Some((sw, _)) = t.branch.filter(|(sw, _)| t.s <= sw + 0.5 && branch_busy) {
                        // [r23-trains] Past its hold point behind another
                        // train that went first: at the switch.
                        limit = limit.min(clear(sw));
                        held = true;
                    }
                }
                // [r41-rail] (second pass) Short of a single stretch held the
                // other way.
                if let Some(k) = t.next_single().filter(|&k| !t.turn.singles[k].granted && t.s <= t.turn.singles[k].hold + 0.5) {
                    limit = limit.min(t.turn.singles[k].hold);
                    held = true;
                }
                // [r41-rail] (fix pass) Done loading off a branch's track:
                // out once the trains that went in past it are out.
                if branch_taken {
                    limit = limit.min(t.s);
                    held = true;
                }
                if let Some((gap, _)) = ahead {
                    let stand = clear(t.s + (gap - rail::SAFE_GAP).max(0.0));
                    if stand < limit {
                        limit = stand;
                        held |= gap < rail::BLOCK;
                    }
                }
                let room = (limit - t.s).max(0.0);
                let v_stop = (2.0 * rail::BRAKE * room).sqrt();
                let v_want = t.speed.min(v_stop);
                t.v = if t.v < v_want { (t.v + rail::ACCEL * seconds).min(v_want) } else { v_want };
                let mut step = (t.v * seconds).min(room).min((target - t.s).max(0.0));
                // A crossing not yet closed: stopped short of it (the
                // crossing closes ahead of the train; this is the
                // fallback).
                let mut at_crossing = None;
                if let Some((h, k)) = crossing.filter(|&(h, _)| h < t.s + step + 0.01) {
                    step = (h - t.s).clamp(0.0, step);
                    at_crossing = Some(k);
                    t.v = step / seconds.max(0.01);
                }
                t.s += step;
                t.held = held && step < 0.5;
                // [r41-rail] How long it has stood waiting for its branch.
                t.queued = if t.held && t.hold_point().is_some_and(|h| (t.s - h).abs() <= 0.5) { t.queued + seconds } else { 0.0 };
                t.turn.single_wait = if t.held && t.waiting_single() { t.turn.single_wait + seconds } else { 0.0 };
                if let Some(k) = at_crossing.filter(|_| step < 0.01 || t.s >= crossing.map_or(f32::MAX, |c| c.0) - 0.01) {
                    self.level_crossings.trains_waiting.push(id);
                    if !waited.contains(&id) {
                        if let Some(c) = self.level_crossings.list.get_mut(k) {
                            c.trains_held += 1;
                        }
                    }
                }
                if t.s >= target - 0.01 {
                    t.v = 0.0;
                    Some(calling)
                } else {
                    None
                }
            };
            match arrived {
                Some(true) => self.train_arrived(id),
                Some(false) => {
                    let Some(mut t) = self.rail.trains.remove(id) else { continue };
                    let pos = t.head();
                    let left = std::mem::take(&mut t.cargo);
                    if !left.is_empty() {
                        self.freight_left_town(left);
                    }
                    for p in t.passengers {
                        if let Some(c) = self.citizens.get_mut(p) {
                            c.transit = None;
                        }
                        self.strand_driver(p, pos);
                    }
                }
                None => {}
            }
        }
        // Riders ride along.
        let heads: Vec<(Vec<CitizenId>, Vec2, f32)> = self.rail.trains.values().map(|t| (t.passengers.clone(), t.head(), t.vehicle_pose(0).1)).collect();
        for (ps, pos, heading) in heads {
            for p in ps {
                if let Some(c) = self.citizens.get_mut(p) {
                    c.pos = pos;
                    c.prev_pos = pos;
                    c.heading = heading;
                }
            }
        }
        // The counts are tallied in `update_economy`; only the countdown is
        // worth keeping to the minute.
        self.rail.stats.trains = self.rail.trains.len() as u32;
        self.plan_rail_day_trips();
        self.rail.stats.next_passenger_in = if self.stations.is_empty() && self.halts.is_empty() {
            0
        } else {
            // [r4-timetable] The headway in force now; out of hours, until
            // the first train of the morning.
            let m = self.clock.minute_of_day() as u32;
            match self.rail.headway_at(m) {
                Some(h) => h.saturating_sub(tick.saturating_sub(self.rail.last_passenger_tick)) as u32,
                None => (self.rail.schedule().next_running(tick, crate::timetable::Kind::Rail) - tick) as u32,
            }
        };
    }

    /// A train stands at a station or yard: people off and on, goods off.
    pub(super) fn train_arrived(&mut self, id: TrainId) {
        let (at, kind) = {
            let t = &mut self.rail.trains[id];
            t.dwell = rail::DWELL_SECONDS;
            t.dwell_total = t.dwell;
            (t.stops[t.next_stop].0, t.kind)
        };
        match kind {
            // [dock-access] A station off the roads: the train stands its
            // time and goes on; nobody could walk away from it.
            TrainKind::Passenger if !self.stations.contains(&at) => {}
            TrainKind::Passenger => {
                let entrance = self.building_entrance(at).unwrap_or(self.rail.trains[id].head());
                let passengers = self.rail.trains[id].passengers.clone();
                let mut keep: Vec<CitizenId> = Vec::new();
                for p in passengers {
                    let off = self.citizens.get(p).and_then(|c| c.transit).is_none_or(|t| !matches!(t.leg, TransitLeg::Rail { alight, .. } if alight != at));
                    if !off {
                        keep.push(p);
                        continue;
                    }
                    let Some(trip) = self.citizens.get_mut(p).and_then(|c| {
                        c.pos = entrance;
                        c.prev_pos = entrance;
                        c.activity = Activity::Idle;
                        c.transit.take()
                    }) else {
                        continue;
                    };
                    self.travel_to_impl(p, Some(trip.target), trip.purpose, true, false);
                }
                let name = self.buildings.get(at).map(|b| b.name.clone()).unwrap_or_default();
                // [r39-people] Only those it takes where they are going: it
                // took everyone, and whoever wanted a station it had left
                // behind was carried off the map and walked home from there.
                let ahead: Vec<BuildingId> = self.rail.trains[id].stops.iter().skip(self.rail.trains[id].next_stop + 1).map(|s| s.0).collect();
                let boarding = self.board_waiting(|t| matches!(&t.leg, TransitLeg::Rail { board, alight } if *board == at && ahead.contains(alight)), rail::TRAIN_CAPACITY.saturating_sub(keep.len()), rail::RAIL_FARE, Flow::RailFares, Item::Building(at), &format!("Took the train from {name}."));
                let tick = self.clock.tick;
                let hour = self.clock.minute_of_day() as u32 / 60;
                for p in boarding {
                    let waited = self.citizens[p].transit.map_or(0, |t| if t.since > 0 { tick.saturating_sub(t.since) } else { 0 });
                    self.rail.timeline.board(hour, 1, waited as u32);
                    self.citizens[p].activity = Activity::OnTrain { train: id };
                    keep.push(p);
                    self.rail.stats.fares_today += rail::RAIL_FARE;
                    self.rail.stats.riders_today += 1;
                }
                self.rail.trains[id].passengers = keep;
                // [pt-transit] And whoever it brings from out of town.
                self.rail_arrivals(at);
            }
            TrainKind::Freight => {
                if !self.buildings.contains_key(at) {
                    return;
                }
                // [freight] The loads for this yard come off; then exports
                // go on, as much as the wagons have room for (the rest wait
                // on the apron for the next train).
                let t = &mut self.rail.trains[id];
                let (queued, stay): (Vec<Cargo>, Vec<Cargo>) = std::mem::take(&mut t.cargo).into_iter().partition(|c| c.from == at);
                t.cargo = stay;
                t.unloaded += queued.iter().map(|c| c.amount).sum::<f32>();
                let room = (t.freight_capacity() - t.freight_aboard()).max(0.0);
                let b = &mut self.buildings[at];
                // [r23-trains] (third pass) The runway the cranes work along.
                let runway = b.rail.as_ref().map_or(0.0, |l| l.platform[0].distance(l.platform[1]));
                let exports = b.rail_outbound.min(room);
                b.rail_outbound -= exports;
                if b.rail_outbound < 1e-3 {
                    b.rail_outbound = 0.0;
                }
                self.rail.trains[id].exports += exports;
                // [r4] (K33) The yard crane's work, box by box: this yard's
                // imports off, then the exports on into the slots left, and
                // the train stands as long as that takes.
                let off_ids: Vec<crate::containers::BoxId> = {
                    let t = &mut self.rail.trains[id];
                    let mut moves = 0u8;
                    let mut off = Vec::new();
                    for b in t.boxes.iter_mut().filter(|b| b.yard == Some(at) && b.lift == rail::Lift::Aboard) {
                        b.lift = rail::Lift::Off(moves);
                        moves = moves.saturating_add(1);
                        off.extend(b.id);
                    }
                    let mut teu = ((exports / rail::TEU_UNITS).ceil() as usize).min(64);
                    let free = rail::free_slots(&t.boxes.iter().filter(|b| !matches!(b.lift, rail::Lift::Off(_))).copied().collect::<Vec<_>>(), t.cars);
                    let mut slots = free.into_iter().peekable();
                    while teu > 0 {
                        let Some((wagon, slot)) = slots.next() else { break };
                        let forty = teu >= 2 && slot == 0 && slots.peek() == Some(&(wagon, 1));
                        if forty {
                            slots.next();
                        }
                        let seed = crate::hash::mix(slotmap::Key::data(&at).as_ffi(), ((t.boxes.len() as u64) << 8) ^ moves as u64 ^ self.clock.tick) as u32;
                        t.boxes.push(rail::BoxLoad { wagon, slot, forty, kind: rail::BoxKind::Dry, resource: None, yard: None, seed, lift: rail::Lift::On(moves), id: None });
                        moves = moves.saturating_add(1);
                        teu -= if forty { 2 } else { 1 };
                    }
                    // [r23-trains] As long as the gantry cranes take at a
                    // real crane's rate: two, and a third for a train longer
                    // than the runway.
                    t.dwell = rail::yard_call_seconds(&t.boxes, rail::cranes_for(t.length(), runway));
                    t.dwell_total = t.dwell;
                    off
                };
                // [K34] The boxes set down here are in the yard now, and
                // empties stored here are what the exports go out in.
                {
                    let on = self.rail.trains[id].boxes.iter().filter(|b| matches!(b.lift, rail::Lift::On(_)) && b.id.is_none()).count();
                    let mut ids = self.boxes_train_call(at, &off_ids, on).into_iter();
                    for b in self.rail.trains[id].boxes.iter_mut().filter(|b| matches!(b.lift, rail::Lift::On(_)) && b.id.is_none()) {
                        b.id = ids.next().flatten();
                    }
                }
                for cargo in queued {
                    self.rail.stats.freight_in_today += cargo.amount;
                    // Into a cargo hub on the yard's siding, else a lorry.
                    self.unload_freight(at, cargo);
                }
            }
        }
    }

    /// People waiting at a stop or station whose leg `pred` accepts board,
    /// up to `capacity`: each pays `fare` into the treasury under `flow`
    /// and remembers `memory`. The caller seats them in its vehicle. The
    /// fares are itemised under `item` (the bus line, the station).
    pub(super) fn board_waiting(&mut self, pred: impl Fn(&TransitTrip) -> bool, capacity: usize, fare: f32, flow: Flow, item: Item, memory: &str) -> Vec<CitizenId> {
        crate::prof_scope!("board_waiting");
        let tick = self.clock.tick;
        // [perf] Everyone waiting for anything, listed once a tick (in slot
        // order, as a scan of every citizen would find them), instead of a
        // scan of the whole town at every stop a bus or train calls at.
        // Each is checked again here: they may have boarded or given up.
        let waiting = match self.waiting_cache.take() {
            Some((t, v)) if t == tick => v,
            _ => self.citizens.iter().filter(|(_, c)| matches!(c.activity, Activity::Waiting { .. })).map(|(id, _)| id).collect(),
        };
        let boarding: Vec<CitizenId> = waiting
            .iter()
            .copied()
            .filter(|&id| self.citizens.get(id).is_some_and(|c| matches!(c.activity, Activity::Waiting { .. }) && c.transit.as_ref().is_some_and(&pred)))
            .take(capacity)
            .collect();
        self.waiting_cache = Some((tick, waiting));
        for &p in &boarding {
            self.pay_city(Account::Person(p), flow, fare, Some(item.clone()));
            self.citizens[p].remember(tick, memory.to_string());
        }
        boarding
    }

    /// [bike-racks] How many are still waiting whose trip `pred` accepts
    /// (after `board_waiting` this tick, from its list).
    pub(super) fn still_waiting(&self, pred: impl Fn(&TransitTrip) -> bool) -> usize {
        let Some((_, v)) = self.waiting_cache.as_ref().filter(|(t, _)| *t == self.clock.tick) else { return 0 };
        v.iter().filter(|&&id| self.citizens.get(id).is_some_and(|c| matches!(c.activity, Activity::Waiting { .. }) && c.transit.as_ref().is_some_and(&pred))).count()
    }
}

/// [r19-qa2] The first word of a civic name, for a railway station's
/// name: "Fire" became "Fire Station", which reads as the fire service's.
fn station_word(word: &str) -> &str {
    match word {
        "Fire" => "Beacon",
        w => w,
    }
}

#[cfg(test)]
mod station_name_tests {
    #[test]
    fn no_railway_station_is_called_fire_station() {
        assert_eq!(super::station_word("Fire"), "Beacon");
        assert_eq!(super::station_word("Library"), "Library");
    }

    /// [r19-qa2] Stations placed one after another never share a name.
    #[test]
    fn stations_never_share_a_name() {
        let mut w = crate::World::new(crate::WorldConfig::test_town());
        w.economy.treasury = 2_000_000.0;
        let mut names = Vec::new();
        for i in 0..8 {
            if let Ok(id) = w.place_rail_facility(crate::rail::RailFacility::Station, crate::Vec2::new(-1400.0 + i as f32 * 300.0, -462.0)) {
                names.push(w.buildings[id].name.clone());
            }
        }
        assert!(names.len() >= 4, "stations placed: {names:?}");
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "{names:?}");
    }
}
