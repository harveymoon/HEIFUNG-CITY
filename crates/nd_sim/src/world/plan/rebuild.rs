//! The rebuild from the master plan: roads laid, lots recut, buildings
//! carried over (or bought out), and everything keyed by lot or road
//! following.

use super::*;

/// [r19-midnight] What `lay_roads` gives: the network, and the raised ways
/// (key, built polyline, levels, deck half width).
pub(in crate::world) type LaidRoads = (RoadNetwork, Vec<(u64, Vec<Vec2>, Vec<f32>, f32)>);

/// [r25-keep] (PT30-13) A widened street may take this deep a strip off a
/// built lot (a lane and a kerb) and this share of its area: the lot
/// shrinks and the building stays. More, and the works take the building.
pub const KEEP_TRIM_DIST: f32 = 4.0;
pub const KEEP_TRIM_AREA: f32 = 0.25;

/// [r25-keep] (PT30-13) `World::lots_to_hold`: the built lots a rebuild
/// leaves in place.
#[derive(Clone, Debug, Default)]
pub(in crate::world) struct HeldLots {
    /// Every lot held.
    pub lots: std::collections::BTreeSet<LotId>,
    /// Those near the works: the parcel cut goes round their outlines.
    pub near: Vec<LotId>,
    /// Held lots a widened street takes a strip of, and what is left.
    pub trimmed: BTreeMap<LotId, Vec<Vec2>>,
    /// Buildings whose ground the works take (a road over it, or no way
    /// left to front): bought out.
    pub taken: std::collections::HashSet<BuildingId>,
    /// The whole city is cut afresh: every held outline is a pin.
    pub pin_all: bool,
}

impl World {
    /// [interchange] Rebuild roads, lots and lanes from the master plan as
    /// implementing does, with nothing changed in the plan: the network is
    /// laid again with the current road-building rules (the `rebuild_roads`
    /// dev command, and probes comparing old saves).
    pub fn rebuild_from_plan(&mut self) {
        self.rebuild_from_master();
    }

    pub(in crate::world) fn rebuild_from_master(&mut self) {
        self.rebuild_from_master_with(false);
    }

    /// [stable-parcels] `rebuild_from_master`; a `trial` (the project
    /// check's copy of the world) stops once the lots and buildings are
    /// settled: what it asks (the structures lost, the columns' room) is
    /// known by then, and the ground, lanes, walks and coverage after it
    /// were most of its cost.
    pub(in crate::world) fn rebuild_from_master_with(&mut self, trial: bool) {
        self.rebuild_from_master_laid(trial, None);
    }

    /// [r19-midnight] `rebuild_from_master_with`, with the roads already
    /// laid from this very plan (`lay_roads(&self.master)`) when given.
    /// Whether it laid the roads a second time, for a path cut back with
    /// its park (`settle_path_links`): what was worked out on `laid` is out
    /// of date then.
    pub(in crate::world) fn rebuild_from_master_laid(&mut self, trial: bool, laid: Option<LaidRoads>) -> bool {
        crate::prof_scope!("rebuild");
        crate::prof!("rb.plan_changed", self.plan_changed());

        // Roads.
        let (mut roads, raised) = match laid {
            Some(l) => l,
            None => crate::prof!("rb.lay_roads", self.lay_roads(&self.master)),
        };
        // A zoning edit, or a facility fused onto what is there, gives back
        // exactly the roads that are built. Then the network, its ids and
        // everything hanging off them (lanes, vehicles, trains, bus stops,
        // signals, takeover blocks) stay as they are: only lots are re-cut.
        let roads_changed = !same_layout(&self.roads, &roads);
        let (mut lanes_ahead, mut streets_ahead) = (None, None);
        // [r25-site2] What could not be laid, for the plan's warnings.
        let faults = std::mem::take(&mut roads.faults);
        for f in &faults {
            eprintln!("[plan] {f}");
        }
        if roads_changed {
            // [r32-edit] (Step 6.3) What changed, for what follows the roads.
            roads.changed = std::sync::Arc::new(crate::prof!("rb.diff", crate::roads::RoadDiff::between(&self.roads, &roads)));
            roads.version = self.roads.version + 1;
            self.roads.set(roads);
            self.mark_bridges();
            crate::prof!("rb.components", self.rebuild_road_components());
            // [r38-edit] The streets' names, beside the lots: nobody asks
            // for one until buildings come down (`streets_ahead` below).
            let (roads, streets, seed) = ((*self.roads).clone(), self.streets.clone(), self.config.seed);
            streets_ahead = Some(crate::par::ahead(move || {
                let mut streets = streets.clone();
                streets.update(&roads, seed);
                streets
            }));
            // [r38-edit] The new lanes depend on the roads alone: laid on a
            // thread while the lots are cut, and put in place below, so
            // whoever the works pull down still sees the old ones.
            if !trial && !crate::roads::full_rebuild() {
                let (roads, legacy_arms) = ((*self.roads).clone(), self.traffic.net.legacy_arms);
                lanes_ahead = Some(crate::par::ahead(move || crate::traffic::LaneNetwork::laid(&roads, legacy_arms)));
            }
        } else {
            // [r32-edit] (Step 6.3) The roads as they were: their version
            // stays, so nothing keyed on it (the street meshes, the routes'
            // caches) is redone for a zoning implement. The ground and lots
            // on it are redrawn by their own versions (`ground`, `lots`).
            if !self.roads.changed.is_empty() {
                self.roads.changed = Default::default();
            }
        }
        self.roads.faults = faults;

        // [tools] Columns under the raised roads, placed against the old
        // lots (they still hold the buildings): grown buildings in the way
        // are bought out below.
        let pillar_taken: std::collections::HashSet<BuildingId> = if roads_changed { crate::prof!("rb.pillars", self.place_pillars(&raised, true)) } else { Default::default() };

        // Parcels along every road, the master's zoning onto them, a lot
        // for every zoned parcel; then old lots with buildings are matched
        // to the new ones.
        // [stable-parcels] The lots stay in place while they are rebuilt:
        // those the works do not touch keep their ids, outlines and
        // buildings; `old_lots` is how everything was.
        let old_lots: SlotMap<LotId, Lot> = (*self.lots).clone();
        // (Docks, stations and yards stand on lots of their footprints, made
        // again below.)
        let lockable = |b: BuildingId| self.is_city_building(b) && self.buildings.get(b).is_some_and(|x| x.port.is_none() && x.rail.is_none() && x.airport.is_none() && !x.military);
        let locked: Vec<LotId> = old_lots.iter().filter(|(_, l)| l.building.is_some_and(lockable)).map(|(id, _)| id).collect();
        let parks: Vec<Vec<Vec2>> = old_lots
            .values()
            .filter(|l| l.building.and_then(|b| self.buildings.get(b)).is_some_and(|b| b.land_use == LandUse::Park))
            .map(|l| l.polygon.clone())
            .collect();
        // [r25-keep] (PT30-13) Every other standing building keeps its
        // ground too, unless the works really take it.
        let hold = crate::prof!("rb.hold", self.lots_to_hold(roads_changed));
        let pinned = crate::prof!("rb.lots", self.build_lots_from_parcels(&locked, &parks, true, &hold));
        // Lots on ground too steep to level are left as rough land.
        crate::prof!("rb.grade", self.grade_lots());
        // [waterfront] frontage on the water, and the beaches
        crate::prof!("rb.shore", self.mark_shore_lots());
        // Facilities: their footprints are lots of their own, and zoned lots
        // under them give way.
        // A lot whose centre is under a footprint, or whose outline crosses
        // one, would share ground with the station or yard.
        let footprints = self.structure_footprints();
        self.lots.retain(|_, l| !footprints.iter().any(|fp| point_in_polygon(l.center, fp) || polygons_overlap(&shrink_about_centroid(fp, 0.995), &l.polygon)));
        // [tools] A column takes its lot from the zoning, and so does a deck
        // too low over a lot for a storey under it (parks and the city's
        // own structures stay: a column never stands on one, and a project
        // that would put a deck too low over one is refused).
        if !self.pillars.is_empty() || self.roads.alive_segments().any(|(sid, _)| self.roads.spans_lots(sid)) {
            let drop: Vec<LotId> = self
                .lots
                .iter()
                .filter(|(id, l)| l.land_use != LandUse::Park && !pinned.contains(id))
                .filter(|(_, l)| self.pillars_on(&l.polygon) || self.deck_cap_of(&l.polygon) == Some(0))
                .map(|(id, _)| id)
                .collect();
            // [p1-sim] Its parcels are no lot's (they kept naming the lost
            // one as built); parcels marked `under_deck` are never zoned, so
            // this is only a joined lot whose union reaches a column.
            for p in self.parcels.parcels.iter_mut().filter(|p| p.lot.is_some_and(|l| drop.contains(&l))) {
                p.lot = None;
                p.land_use = None;
            }
            for id in drop {
                self.lots.remove(id);
            }
        }
        let fids: Vec<FacilityId> = self.facilities.keys().collect();
        for fid in fids {
            // A facility with no street anywhere to front gets no lot this
            // time round; its building goes with the old lot below.
            self.facilities[fid].lot = self.facility_lot(fid).map(|lot| self.lots.insert(lot));
        }
        let pids: Vec<crate::ports::PortId> = self.ports.ports.keys().collect();
        for pid in pids {
            self.ports.ports[pid].lot = self.port_lot(pid).map(|lot| self.lots.insert(lot));
        }
        // [airport] An airport's whole field is its lot.
        let aids: Vec<crate::airport::AirportId> = self.airports.airports.keys().collect();
        for aid in aids {
            self.airports.airports[aid].lot = self.airport_lot(aid).map(|lot| self.lots.insert(lot));
        }
        // [r34-offroad] The military base's whole footprint is its lot.
        if self.military.base.is_some() {
            let lot = self.base_lot().map(|lot| self.lots.insert(lot));
            if let Some(b) = self.military.base.as_mut() {
                b.lot = lot;
            }
        }
        if let Some(named) = streets_ahead.map(crate::par::Ahead::take) {
            self.streets = named;
        }
        #[cfg(feature = "profile")]
        let _match = crate::prof::Guard::new("rb.match");
        // Match old lots to new ones through a coarse grid of the new lots'
        // bounding boxes, so a rebuild costs lots × neighbours, not lots².
        let grid = LotGrid::new(&self.lots);
        // (building, where it stood, pulled down for the works?)
        let mut demolish: Vec<(BuildingId, Vec2, bool)> = Vec::new();
        // Old lot key to the new lot its building moved onto.
        let mut carried: HashMap<LotId, LotId> = HashMap::new();
        // [land] A building over merged plots names each of them; only its
        // primary lot moves the building, the others follow as extras.
        let primary_of: HashMap<BuildingId, LotId> = self.buildings.iter().map(|(id, b)| (id, b.lot)).collect();
        let mut extras: HashMap<BuildingId, Vec<LotId>> = HashMap::new();
        for (old_id, old) in old_lots.iter() {
            let Some(bid) = old.building else { continue };
            // [stable-parcels] Still on its lot, which the works left as it
            // was: it stays, unless a column or a deck now takes it.
            if self.lots.get(old_id).is_some_and(|l| l.building == Some(bid)) {
                let floors = self.buildings.get(bid).map_or(0, |b| b.floors);
                let taken = !self.is_city_building(bid) && (pillar_taken.contains(&bid) || self.deck_cap(old_id).is_some_and(|cap| floors > cap));
                if !taken {
                    carried.insert(old_id, old_id);
                    if primary_of.get(&bid).is_some_and(|p| *p != old_id) {
                        extras.entry(bid).or_default().push(old_id);
                    }
                    continue;
                }
                self.lots[old_id].building = None;
                if primary_of.get(&bid).is_some_and(|p| *p != old_id) {
                    continue;
                }
                demolish.push((bid, old.center, true));
                continue;
            }
            if primary_of.get(&bid).is_some_and(|p| *p != old_id) {
                let found = grid
                    .near(old.center, 6.0)
                    .into_iter()
                    .filter(|id| self.lots[*id].building.is_none() && self.lots[*id].contains(old.center))
                    .find(|id| !outlines_differ(&old.polygon, &self.lots[*id].polygon, EXPROPRIATE_AREA_TOL, EXPROPRIATE_DIST_TOL));
                if let Some(new_lot) = found {
                    carried.insert(old_id, new_lot);
                    self.lots[new_lot].building = Some(bid);
                    extras.entry(bid).or_default().push(new_lot);
                }
                continue;
            }
            // [free-placement] City buildings (city parking too) stay on the
            // city lot under them: their own recut ground, kept while it
            // fronts any way at all, whatever its shape (a road far off
            // reshaping the block must not take a plant).
            let civic = self.is_city_building(bid);
            let fits = |id: LotId, l: &Lot| l.usable() || (civic && pinned.contains(&id) && crate::zoning::fronts_a_way(&l.polygon, &self.roads));
            let found = grid
                .near(old.center, 6.0)
                .into_iter()
                .map(|id| (id, &self.lots[id]))
                .filter(|(id, l)| l.building.is_none() && fits(*id, l))
                .map(|(id, l)| (id, if l.contains(old.center) { 0.0 } else { l.center.distance(old.center) }))
                .filter(|(_, d)| *d < 6.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id);
            let floors = self.buildings.get(bid).map_or(0, |b| b.floors);
            match found {
                // [tools] Bought out for a column, or too tall for the deck
                // now spanning over it.
                _ if !civic && pillar_taken.contains(&bid) => demolish.push((bid, old.center, true)),
                Some(new_lot) if !civic && self.deck_cap(new_lot).is_some_and(|cap| floors > cap) => demolish.push((bid, old.center, true)),
                // Eminent domain: a parcel reshaped by road or path works
                // cannot keep its building, even if a lot is still there.
                Some(new_lot)
                    if !civic
                        // [r18-parking] Not the building cutting its own alley.
                        && !self.vehicles.market.keep_through_works.contains(&bid)
                        && outlines_differ(&old.polygon, &self.lots[new_lot].polygon, EXPROPRIATE_AREA_TOL, EXPROPRIATE_DIST_TOL) =>
                {
                    // [r25-keep] Only road works are road works: a park or
                    // a lot the zoning alone re-cut is the player's own
                    // clearing.
                    demolish.push((bid, old.center, roads_changed));
                }
                Some(new_lot) => {
                    carried.insert(old_id, new_lot);
                    self.lots[new_lot].building = Some(bid);
                    if let Some(b) = self.buildings.get_mut(bid) {
                        b.lot = new_lot;
                    }
                }
                // [r25-keep] Its ground went to the works (a road over it,
                // or no way left to front): bought out, and said so. Only
                // ground the player unzoned is his own bulldozing.
                // [r25-roadfix] (A5) And a zoned building whose ground the
                // re-cut along changed roads did not give back is road works
                // too, as the plan listed it: Onyx Habitat on Harvey's day-108
                // city was listed "road works" and pulled down "bulldozed".
                None => demolish.push((bid, old.center, !civic && (hold.taken.contains(&bid) || (roads_changed && hold.lots.contains(&old_id))))),
            }
        }
        // [r42-hkbugs] (B11) What each building the works pull down costs to
        // buy out, on the ground it stood on, as the plan listed it. Not a
        // firm's own alley works: it bought the plot itself.
        let prices: Vec<f64> = if self.vehicles.market.keep_through_works.is_empty() {
            let area = |b: &Building| b.plot.lots(b.lot).iter().filter_map(|l| old_lots.get(*l)).map(|l| l.area()).sum::<f32>();
            demolish.iter().map(|(bid, ..)| self.buildings.get(*bid).map_or(0.0, |b| self.buy_out_on(*bid, area(b)))).collect()
        } else {
            vec![0.0; demolish.len()]
        };
        // [land] Extras follow their building; bought plots still waiting
        // are let go (the works changed them).
        for (bid, b) in self.buildings.iter_mut() {
            b.plot.extra_lots = extras.remove(&bid).unwrap_or_default();
            b.plot.pending_lots.clear();
        }
        self.estate.reserved.clear();
        // [relocate] Where each building stood, for a business that moves.
        let old_site: HashMap<BuildingId, (f32, LandUse)> = old_lots.iter().filter_map(|(_, l)| l.building.map(|b| (b, (l.area(), l.land_use)))).collect();
        for ((bid, at, expropriated), price) in demolish.into_iter().zip(prices) {
            if let Some(&(area, lu)) = old_site.get(&bid) {
                self.pack_business_at(bid, "the road works", at, area, lu);
            }
            self.pay_buy_out(bid, price);
            if expropriated {
                // [review] The old key is stale after the recut: the null key.
                self.buy_out(bid, LotId::default(), Some(at), "Our block was pulled down for the road works. Homeless again.");
                self.tag_demolition(bid, crate::buildings::DemolitionReason::RoadWorks);
            } else {
                self.demolish_with(bid, Some(at), None);
                self.tag_demolition(bid, crate::buildings::DemolitionReason::Bulldozed);
            }
        }

        #[cfg(feature = "profile")]
        drop(_match);
        // Everything else that names a lot by key follows it to its new key.
        crate::prof!("rb.remap", self.remap_lot_keys(&old_lots, &grid, &carried));
        // [free-placement] City buildings' lots are the city's (an older
        // save's first rebuild switches them); city ground whose building did
        // not survive the works goes back to the plan.
        self.settle_city_ground(&pinned, false);
        if trial {
            return false;
        }

        // Road heights and the ground they are graded into; new bridges are paid for.
        let job = crate::prof!("rb.heights", self.rebuild_road_heights());
        self.charge_bridges();
        // [r2-traffic] Parked cars keep their slots under the new ids
        // before anyone stranded by the rebuild looks for a free one.
        if roads_changed {
            self.remap_kerb_slots();
        }
        crate::prof!("rb.parks", self.plan_walk_grounds());
        // [r33-edit] The ground is graded on a thread while the cars are
        // carried over to the new lanes, and [r38-edit] the walk graph laid
        // on another (none reads the others' work, and nothing before them
        // reads the ground).
        let ((built, walk), carried) = {
            let (ground, landscape, roads, road_z, road_inner, lots, traffic) = (&self.ground, &self.landscape, &self.roads, &self.road_z, &self.road_inner, &self.lots, &mut self.traffic);
            let (land_value, placed, version) = (&self.land_value, &self.crosswalks.placed, self.walk.version + 1);
            crate::prof!("rb.ground_walk_lanes", crate::par::beside(
                || {
                    crate::par::beside(
                        || crate::world::water::ground_of(&job, ground, landscape, roads, road_z, road_inner, lots),
                        || Self::walk_graph_of(roads, lots, land_value, placed, version),
                    )
                },
                || roads_changed.then(|| crate::prof!("rb.lanes", traffic.rebuild_carrying(roads, lanes_ahead.map(crate::par::Ahead::take)))),
            ))
        };
        crate::prof!("rb.ground", self.set_ground(built));

        if let Some(report) = carried {
            crate::prof!("rb.traffic", self.after_carry(report));
            // Trains ran on track that may be gone or re-laid, and their stops
            // and node ids are stale either way: everyone gets off where the
            // train stands and the next headway brings fresh ones.
            self.clear_trains();
            self.resnap_bus_stops();
        }
        // [carlife] Parked cars on streets that changed find a kerb again.
        crate::prof!("rb.kerbs", self.refresh_kerbs());
        crate::prof!("rb.walk", self.finish_walk_graph(walk));
        // [r42-hkbugs] After the walk graph: whether people can walk to a
        // dock or a station is read off it (`city_walks`).
        crate::prof!("rb.links", { self.refresh_rail_links(); self.refresh_port_links(); self.refresh_airport_links() });
        // [r4-flags-sim] Footbridges and buttons follow a crosswalk that
        // moved with its junction (Harvey moved a junction a little and
        // "all the footbridges I made are now gone", flag day 8).
        if roads_changed && self.reanchor_crossing_rules() {
            self.build_walk_graph();
        }
        // [r40-junction] (PT31-5) What stands beside the streets keeps off
        // the asphalt the works laid: food trucks to a clear pitch, the
        // pavement's bike racks out to the new curb (after the footbridges,
        // which they keep clear of).
        if roads_changed {
            crate::prof!("rb.trucks", self.resettle_food_trucks());
            if crate::prof!("rb.racks", self.racks_on_asphalt()) {
                self.refresh_bike_racks();
            }
        }
        // [fix/buildings-ui] Camps the works paved over move on now (G16).
        crate::prof!("rb.camps", self.move_camps_on(false));
        // Coverage is per lot key: the old map names other lots now.
        crate::prof!("rb.coverage", self.refresh_coverage());

        self.events.push(SimEvent::RoadsChanged);
        self.events.push(SimEvent::LotsChanged);
        self.events.push(SimEvent::PlanChanged);
        // [park-paths] Paths whose park went with these works are cut back.
        crate::prof!("rb.paths", self.settle_path_links())
    }

    /// [r25-keep] (PT30-13) The lots that keep their place through this
    /// rebuild because a building stands on them: every grown building's
    /// lot (the city's own are `locked` already), unless the works really
    /// take its ground. Called with the new roads laid and the old lots
    /// and parcels still in place.
    ///
    /// A lot is lost to the works only when a street's or a track's
    /// corridor now runs over it by more than a lane's strip (a strip
    /// within `KEEP_TRIM_DIST` and `KEEP_TRIM_AREA` is cut off and the lot
    /// shrinks: `trimmed`), or when it fronted a way and no longer fronts
    /// any. A building over several plots keeps all of them or none.
    /// Ground the player unzoned is not held (erasing a zone clears it, as
    /// before), nor the lot of a building cutting its own alley. A zoned
    /// park is held like any building.
    ///
    /// Before this, a lot whose parcels the recut touched was cut and
    /// joined again from scratch and its building pulled down whenever the
    /// new outline differed: a side street off Zenith Avenue in Harvey's
    /// island city took nine buildings up to 100 m off, on both sides.
    pub(in crate::world) fn lots_to_hold(&self, roads_changed: bool) -> HeldLots {
        let mut out = HeldLots::default();
        // The plan's zoning on the parcels as they are: which lots the
        // player has unzoned.
        let zoning = parcel_zoning(&self.parcels, &self.master);
        let mut zoned: HashMap<LotId, bool> = HashMap::new();
        for (i, p) in self.parcels.parcels.iter().enumerate() {
            if let Some(l) = p.lot {
                *zoned.entry(l).or_default() |= zoning[i].is_some();
            }
        }
        // Where the roads changed (None: everywhere, or not known).
        let changes: Option<Vec<crate::zoning::Change>> = if roads_changed {
            let (water, clip, shore) = self.cut_inputs();
            let basis = crate::zoning::CutBasis::of(&self.roads, &water, clip, shore);
            let bits = |c: Option<(Vec2, Vec2)>| c.map(|(lo, hi)| [lo.x, lo.y, hi.x, hi.y].map(f32::to_bits));
            if self.parcel_cut.raw.is_empty() || bits(self.parcel_cut.basis.clip) != bits(clip) { None } else { self.parcel_cut.basis.changes_to(&basis) }
        } else {
            Some(Vec::new())
        };
        out.pin_all = changes.is_none();
        // Within `reach` of a changed road piece (the works themselves at
        // 80 m; the parcel cut, which recuts whole chunks of a block, at
        // 400 m).
        let near = |l: &Lot, reach: f32| match &changes {
            None => true,
            Some(c) => {
                let r = l.polygon.iter().map(|p| p.distance(l.center)).fold(0.0, f32::max);
                c.iter().any(|c| c.at.distance(l.center) < r + c.hw + reach)
            }
        };
        // A footpath laid by these works that runs through the lot (more
        // than a metre and a half inside it): paths cut no corridor, so
        // `corridor_over` does not see them.
        let path_through = |l: &Lot| {
            let (lo, hi) = crate::geom::bounds(&l.polygon);
            self.roads.segments_in_box(lo - Vec2::splat(4.0), hi + Vec2::splat(4.0)).into_iter().any(|sid| {
                let s = self.roads.segment(sid);
                if !s.alive || s.tunnel || s.kind != RoadKind::Path || self.roads.spans_lots(sid) {
                    return false;
                }
                let (a, b) = self.roads.segment_points(sid);
                // New: the works changed it along its whole length (a street
                // that only crosses an old path changes it at one point) and
                // no piece of the roads as they were lay there (a path cut
                // short by the works is the old path still). Not known what
                // changed: the lot is given the benefit of the doubt.
                let on_old = |p: Vec2| self.parcel_cut.basis.pieces.iter().any(|o| crate::geom::distance_to_polyline(p, &[o.a, o.b]) < 0.3);
                let new = changes.as_ref().is_some_and(|c| [a, a.lerp(b, 0.5), b].iter().all(|p| c.iter().any(|c| c.along && c.at.distance(*p) < 4.5))) && !(on_old(a) && on_old(b) && on_old(a.lerp(b, 0.5)));
                if !new {
                    return false;
                }
                let n = a.distance(b).ceil().max(1.0) as usize;
                (0..=n).map(|k| a.lerp(b, k as f32 / n as f32)).any(|p| point_in_polygon(p, &l.polygon) && crate::geom::distance_to_outline(p, &l.polygon) > 1.5)
            })
        };
        // Left with no way to front (neither at an edge nor as lots are
        // judged when they are made).
        let cut_off = |l: &Lot, poly: &[Vec2]| {
            !l.landlocked
                && !crate::zoning::fronts_a_way(poly, &self.roads)
                && make_lot(l.zone, l.land_use, poly.to_vec(), inner_center(poly), &self.roads).is_none_or(|f| f.landlocked)
        };
        // A corridor these works laid or widened over the lot (one that
        // lay over its edge before is no news).
        let new_corridor = |l: &Lot| crate::zoning::corridor_over_at(&l.polygon, &self.roads).is_some_and(|(_, at)| changes.as_ref().is_none_or(|c| c.iter().any(|c| c.at.distance(at) < c.hw + 12.0)));
        let mut lots_of: BTreeMap<BuildingId, Vec<LotId>> = BTreeMap::new();
        for (id, l) in self.lots.iter() {
            let Some(bid) = l.building else { continue };
            if !self.buildings.contains_key(bid) || self.is_city_building(bid) || l.polygon.len() < 3 {
                continue;
            }
            // (A park stays when its zone is erased, so it is held too.)
            if self.vehicles.market.keep_through_works.contains(&bid) || (zoned.get(&id) != Some(&true) && l.land_use != LandUse::Park) {
                continue;
            }
            lots_of.entry(bid).or_default().push(id);
        }
        for (bid, ids) in lots_of {
            let mut trimmed: Vec<(LotId, Vec<Vec2>)> = Vec::new();
            let mut pins: Vec<LotId> = Vec::new();
            let mut lost = false;
            for &id in &ids {
                let l = &self.lots[id];
                if !near(l, 400.0) {
                    continue;
                }
                pins.push(id);
                if !near(l, 80.0) {
                    continue;
                }
                if path_through(l) {
                    lost = true;
                } else if new_corridor(l) {
                    match crate::zoning::trim_corridors(&l.polygon, &self.roads) {
                        Some(rest) if !outlines_differ(&l.polygon, &rest, KEEP_TRIM_AREA, KEEP_TRIM_DIST) && !crate::zoning::corridor_over(&rest, &self.roads) && !cut_off(l, &rest) => trimmed.push((id, rest)),
                        _ => lost = true,
                    }
                } else if cut_off(l, &l.polygon) {
                    lost = true;
                }
            }
            if lost {
                out.taken.insert(bid);
                continue;
            }
            out.lots.extend(ids.iter().copied());
            out.near.extend(pins);
            out.trimmed.extend(trimmed);
        }
        out
    }

    /// [fix/roads-tools] The road network `plan` lays (and its raised ways:
    /// key, built polyline, levels, deck half width), as the rebuild lays
    /// it; nothing in the world changes.
    #[allow(clippy::type_complexity)]
    /// [r19-ramp] On load, before the roads are laid again: a street the
    /// player set to Car-only with pieces built open that lots front keeps
    /// them open, its setting back to Mixed. Two bugs let a road's pieces
    /// disagree with its setting: a way ending on a road gave the split
    /// pieces its own use, and a use change alone never rebuilt the roads.
    /// Laid again from its setting, such a road would front nothing at once
    /// and pull down everything along it (in Harvey's day-82 city a fire
    /// station, a precinct, a medical centre and three schools on Neon
    /// Parade, set Car-only, whose pieces past a Mixed junction were built
    /// open). Open pieces no lot fronts close as set; pieces built car-only
    /// under a Mixed road (the ramp bug) open again, which only gives land
    /// back. Whether any setting changed.
    pub(in crate::world) fn keep_built_road_use_after_load(&mut self) -> bool {
        let (built, _) = self.built_ways(&self.master);
        let fronted: std::collections::HashSet<SegmentId> = self.lots.values().flat_map(|l| [Some(l.front_segment), l.car_segment]).flatten().collect();
        let mut open: Vec<GestureId> = Vec::new();
        for (gid, drawn, _, fwd, bwd, kind) in built {
            if kind != RoadKind::Street || drawn.len() < 2 || !matches!(self.master.gestures.get(&gid), Some(Gesture::Road { car_only: Some(true), .. })) {
                continue;
            }
            let (fwd, bwd) = if fwd == 0 && bwd == 0 { (1, 1) } else { (fwd, bwd) };
            let on = |p: Vec2| drawn.windows(2).any(|w| crate::geom::project_on_segment(p, w[0], w[1]).1.distance(p) < 1.5);
            let (lo, hi) = crate::geom::bounds(&drawn);
            let mut fronted_open = false;
            for sid in self.roads.segments_in_box(lo - Vec2::splat(2.0), hi + Vec2::splat(2.0)) {
                let s = self.roads.segment(sid);
                if !s.alive || !s.is_street() || ((s.lanes_fwd, s.lanes_bwd) != (fwd, bwd) && (s.lanes_fwd, s.lanes_bwd) != (bwd, fwd)) {
                    continue;
                }
                let (a, b) = self.roads.segment_points(sid);
                if on(a) && on(b) && !s.is_motorway() && fronted.contains(&sid) {
                    fronted_open = true;
                    break;
                }
            }
            if fronted_open {
                open.push(gid);
            }
        }
        for gid in &open {
            if let Some(Gesture::Road { car_only, .. }) = self.master.gestures.get_mut(gid) {
                *car_only = Some(false);
            }
        }
        !open.is_empty()
    }

    /// [r4-crossings] On load: when the plan lays roads other than the
    /// save's (the laying rules changed since: `roads::MIN_PIECE`,
    /// `roads::PATH_MEETS`), rebuild from it now, traffic carried across,
    /// rather than at the player's next edit. Whether it did.
    pub(in crate::world) fn relay_roads_after_load(&mut self) -> bool {
        if self.master.gestures.is_empty() {
            return false;
        }
        let (roads, _) = crate::prof!("rr_lay_roads", self.lay_roads(&self.master));
        if crate::prof!("rr_same_layout", same_layout(&self.roads, &roads)) {
            return false;
        }
        crate::prof!("rr_rebuild_on_load", self.rebuild_on_load());
        // The player's crossing upgrades (footbridges, buttons) are kept by
        // the crossing's middle: one whose crossing moved with the street's
        // nodes (a stub's crosswalk is set back from the junction now) goes
        // to the crossing that took its place.
        if self.reanchor_crossing_rules() {
            self.build_walk_graph();
        }
        true
    }

    /// [r19-compat] The rebuild a load makes (`relay_roads_after_load`):
    /// the player's roads laid again by today's rules, at no cost. The
    /// save's bridges were paid for when they were built; deck the relay
    /// lays a little longer (an abutment moved, a piece split differently)
    /// is not new work, and was charged before (Harvey's day-9 and day-16
    /// saves of city 1a18056a832 lost $3,173 on every load, his day-75
    /// city $2,727). The deck as laid now is the deck paid for.
    pub(in crate::world) fn rebuild_on_load(&mut self) {
        self.bridge_metres = f32::INFINITY;
        self.rebuild_from_master();
        // `charge_bridges` sets it to the deck laid; a rebuild that left
        // before it (nothing to lay) must not leave it unbounded.
        if !self.bridge_metres.is_finite() {
            self.bridge_metres = self.bridge_metres_now();
        }
    }

    /// [r4-crossings] Crossing rules that match no crossing now
    /// (`WalkGraph::apply_upgrades` matches within 2 m) move to the nearest
    /// crossing over a street running the same way within
    /// `REANCHOR_REACH` that no other rule holds. Whether any moved.
    pub(in crate::world) fn reanchor_crossing_rules(&mut self) -> bool {
        const REANCHOR_REACH: f32 = 12.0;
        let dir_of = |c: &crate::walk::Crossing| {
            let (s0, s1) = self.roads.segment_points(c.segment);
            (s1 - s0).normalize_or_zero()
        };
        let live: Vec<(Vec2, Vec2)> = self
            .walk
            .crossings
            .iter()
            .filter(|c| c.kind != crate::walk::CrossingKind::Jay && self.roads.try_segment(c.segment).is_some())
            .map(|c| (c.mid, dir_of(c)))
            .collect();
        let matches = |at: Vec2, dir: Vec2, c: &(Vec2, Vec2)| c.0.distance(at) < 2.0 && c.1.dot(dir).abs() > 0.9;
        let mut held: Vec<bool> = live.iter().map(|c| self.crosswalks.rules.iter().any(|r| matches(r.at, r.dir, c))).collect();
        let mut moved = false;
        for r in &mut self.crosswalks.rules {
            // [r4-edge-bridges] A rule belonging to a junction follows that
            // junction (`fit_crossing_rules`), not the nearest crossing.
            if r.anchor.is_some() || live.iter().any(|c| matches(r.at, r.dir, c)) {
                continue;
            }
            let best = live
                .iter()
                .enumerate()
                .filter(|(k, c)| !held[*k] && c.1.dot(r.dir).abs() > 0.9 && c.0.distance(r.at) <= REANCHOR_REACH)
                .min_by(|a, b| a.1 .0.distance(r.at).total_cmp(&b.1 .0.distance(r.at)).then(a.0.cmp(&b.0)));
            if let Some((k, c)) = best {
                r.at = c.0;
                r.dir = c.1;
                held[k] = true;
                moved = true;
            }
        }
        moved
    }

    /// [r25-roadfix] (A2) A network laid before its pieces knew their road
    /// (`Segment::way`, an older save): the plan laid again, and each piece
    /// takes the road of the piece laid between the same two points. Only
    /// that field changes. Pieces with no match keep None (Bulldoze then
    /// goes by the drawn line, as it did).
    pub(in crate::world) fn fill_road_ways(&mut self) {
        if !self.roads.segments.iter().any(|s| s.alive && s.way.is_none()) || self.roads.segments.iter().any(|s| s.alive && s.way.is_some()) {
            return;
        }
        let (laid, _) = self.lay_roads(&self.master);
        let key = |a: Vec2, b: Vec2| {
            let (a, b) = if (a.x, a.y) <= (b.x, b.y) { (a, b) } else { (b, a) };
            [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
        };
        let ways: HashMap<[u32; 4], u64> = laid
            .alive_segments()
            .filter_map(|(sid, s)| {
                let (a, b) = laid.segment_points(sid);
                s.way.map(|w| (key(a, b), w))
            })
            .collect();
        for i in 0..self.roads.segments.len() {
            if !self.roads.segments[i].alive {
                continue;
            }
            let (a, b) = self.roads.segment_points(crate::roads::SegmentId(i as u32));
            self.roads.segments[i].way = ways.get(&key(a, b)).copied();
        }
    }

    /// Lanes for the new roads, with every vehicle carried across them
    /// (`traffic/remap.rs`): a vehicle on a lane that did not change drives
    /// on as it was, one on a reshaped lane goes on from the new lane under
    /// it. Only one whose street was removed, or that has no way on from
    /// where it stands, leaves the road: through traffic rejoins what is
    /// left of the highway, anything else parks or is stranded there.
    ///
    /// [r33-edit] Once the lanes are laid and the cars carried
    /// (`Traffic::rebuild_carrying`, beside the ground's grading): lane
    /// paths dropped said, tolls and wear, cars with no lane left stranded
    /// or sent on.
    pub(in crate::world) fn after_carry(&mut self, report: crate::traffic::CarryReport) {
        // [r26-lanepaths] Lane paths the junction no longer fits: said.
        for (at, seg, why) in std::mem::take(&mut self.traffic.dropped_lane_paths) {
            let street = self.streets.of(seg).map(|s| s.name.clone()).unwrap_or_default();
            self.events.push(SimEvent::LanePathsDropped { at, street, why: why.to_string() });
        }
        self.apply_tolls();
        // [events] Wear follows the pieces that are still there.
        self.apply_road_wear();
        for (id, car) in report.lost {
            // (A service unit only looks like through traffic: its station
            // recovers it.)
            if Self::is_through_car(&car) && self.services.unit_of_car(id).is_none() && self.resume_through_car(&car) {
                continue;
            }
            self.strand_car(car);
        }
    }

    /// Bus stops follow the streets they sat on, or go. A stop that goes is
    /// taken out the way the player removing it would be
    /// (`stop_removed`), so buses and riders bound for later stops keep
    /// their places on the line.
    pub(in crate::world) fn resnap_bus_stops(&mut self) {
        let ids: Vec<RouteId> = self.transit.routes.keys().collect();
        for rid in ids {
            let snapped: Vec<Option<BusStop>> = self.transit.routes[rid].stops.iter().map(|s| BusStop::snap(&self.roads, s.pos)).collect();
            for (k, s) in snapped.iter().enumerate() {
                if let Some(s) = s {
                    // [QA13] (r19-fix5) The stop keeps its figures and its
                    // place on the way back: snapping afresh made every
                    // stop's counts zero after each road edit and every
                    // load (the Lines window's "yday" 0 on every bus line)
                    // and turned a two-way line's way back into stops out.
                    let old = self.transit.routes[rid].stops[k];
                    let mut s = *s;
                    s.stats = old.stats;
                    s.back = old.back;
                    if s.pos.distance(old.pos) > 1.0 {
                        s.stats.forget_leg();
                    }
                    self.transit.routes[rid].stops[k] = s;
                }
            }
            for k in (0..snapped.len()).rev() {
                if snapped[k].is_none() {
                    self.transit.routes[rid].stops.remove(k);
                    self.stop_removed(rid, k);
                }
            }
        }
        self.transit.refresh_legs(&self.traffic.net);
    }

    /// Every rebuild cuts lots afresh, and a fresh SlotMap hands out the
    /// same keys again in a new order: an old key held anywhere now names
    /// some other lot (and no `.get()` guard notices). Each old key is
    /// mapped to the new lot its building moved onto, else the new lot
    /// under its old centre, and the keys kept elsewhere follow: rubble by
    /// where it lies, camps and footfall still owed to shops by their lot,
    /// campus plots pending an annex, gardens, murals (by their building)
    /// and a street race's meet and finish. Keys with no lot any more are
    /// dropped (a race spot or a group's record of a work gets the null key).
    pub(super) fn remap_lot_keys(&mut self, old_lots: &SlotMap<LotId, Lot>, grid: &LotGrid, carried: &HashMap<LotId, LotId>) {
        let lots = &self.lots;
        let lot_at = |p: Vec2| -> Option<LotId> {
            let near = grid.near(p, 6.0);
            near.iter().copied().find(|&id| lots.get(id).is_some_and(|l| l.contains(p))).or_else(|| {
                near.iter()
                    .filter_map(|&id| lots.get(id).map(|l| (id, l.center.distance(p))))
                    .filter(|(_, d)| *d < 6.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                    .map(|(id, _)| id)
            })
        };
        let map: HashMap<LotId, LotId> = old_lots.iter().filter_map(|(id, l)| carried.get(&id).copied().or_else(|| lot_at(l.center)).map(|n| (id, n))).collect();
        // [r32-ids] (#27) The same lot: kept, or carried with its building.
        // A key bound to its plot follows only this, never the lot that now
        // lies where it was (after a re-cut, often a neighbour's).
        let same = |id: LotId| carried.get(&id).copied().or_else(|| lots.contains_key(id).then_some(id));
        let rubble = std::mem::take(&mut self.services.rubble);
        let rubble: Vec<(LotId, Vec2, u64)> = rubble.into_iter().filter_map(|(lot, at, until)| lot_at(at).or_else(|| map.get(&lot).copied()).map(|n| (n, at, until))).collect();
        self.services.rubble = rubble;
        // [r32-ids] (#27) A nuclear plant's fuel follows its plant's lot.
        let nuclear = std::mem::take(&mut self.goods.nuclear);
        self.goods.nuclear = nuclear.into_iter().filter_map(|(l, f)| same(l).map(|n| (n, f))).collect();
        for camp in &mut self.society.homeless.camps {
            camp.lot = camp.lot.and_then(|l| map.get(&l).copied());
        }
        for c in self.citizens.values_mut() {
            if !c.pending_footfall.is_empty() {
                c.pending_footfall = c.pending_footfall.iter().filter_map(|l| same(*l)).collect();
            }
        }
        // [review] Campus plots being cleared for an annex (their
        // reservation is renewed: the rebuild cleared them all).
        for k in &mut self.corps.campuses {
            k.pending = k.pending.iter().filter_map(|(l, a)| same(*l).map(|n| (n, *a))).collect();
            for (l, _) in &k.pending {
                if self.lots.get(*l).is_some_and(|x| x.building.is_some()) {
                    self.estate.reserved.insert(*l, k.building);
                }
            }
        }
        // [r33-fixes] (r32 review (i)) A densifying deal's neighbour plots
        // follow their building (kept or carried): one carried onto a new
        // lot stays in the deal, so its notice is withdrawn with the deal's.
        self.estate.remap_deal_lots(&same);
        // Gardens by where they grow, murals by their wall's building.
        let gardens = std::mem::take(&mut self.social.gardens);
        self.social.gardens = gardens.into_iter().filter_map(|mut g| (map.get(&g.lot).copied().or_else(|| lot_at(g.pos))).map(|n| { g.lot = n; g })).collect();
        let buildings = &self.buildings;
        let murals = std::mem::take(&mut self.social.murals);
        self.social.murals = murals.into_iter().filter_map(|mut m| (m.building.and_then(|b| buildings.get(b)).map(|b| b.lot).or_else(|| map.get(&m.lot).copied())).map(|n| { m.lot = n; m })).collect();
        for g in self.social.groups.iter_mut() {
            for w in &mut g.works {
                if let crate::social::Work::Mural { lot, .. } | crate::social::Work::Garden { lot, .. } = w {
                    *lot = map.get(lot).copied().unwrap_or_default();
                }
            }
        }
        // A street race's meet and finish.
        if let Some(r) = self.street_events.race.as_mut() {
            for s in [&mut r.meet, &mut r.finish] {
                s.lot = map.get(&s.lot).copied().or_else(|| lot_at(s.centre)).unwrap_or_default();
            }
        }
        // [r26-backlots] (review) Back plots in a neighbour's use follow
        // their plot to its new key, and only while it still touches a lot
        // of the building holding it: a key that now names some other plot
        // (across the map) is dropped, not kept with its homes and jobs.
        let held = std::mem::take(&mut self.estate.backlots);
        let lots = &self.lots;
        let touches = |lid: LotId, by: BuildingId| {
            let Some(l) = lots.get(lid) else { return false };
            lots.values().any(|m| m.building == Some(by) && m.center.distance(l.center) < 200.0 && crate::estate::lots_touch(l, m))
        };
        for (old, r) in held {
            if let Some(n) = map.get(&old).copied().filter(|n| touches(*n, r.by)) {
                self.estate.backlots.entry(n).or_insert(r);
            }
        }
    }

    /// Union-find over the alive street and path segments: two nodes share
    /// a component when a walker or car can get from one to the other.
    pub(in crate::world) fn rebuild_road_components(&mut self) {
        let n = self.roads.nodes.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(parent: &mut [u32], mut x: u32) -> u32 {
            while parent[x as usize] != x {
                let p = parent[x as usize];
                parent[x as usize] = parent[p as usize];
                x = p;
            }
            x
        }
        // [sweep-sim] Streets first: their union is the drive network,
        // then the paths join the walkers' network on top of it.
        for street in [true, false] {
            for (_, seg) in self.roads.alive_segments() {
                if seg.is_rail() || seg.is_street() != street {
                    continue;
                }
                let (a, b) = (find(&mut parent, seg.a.0), find(&mut parent, seg.b.0));
                if a != b {
                    parent[a as usize] = b;
                }
            }
            if street {
                self.drive_component = (0..n as u32).map(|i| find(&mut parent, i)).collect();
            }
        }
        self.road_component = (0..n as u32).map(|i| find(&mut parent, i)).collect();
        self.connectivity.mark_dirty();
    }

    /// Component id of a road node, if the node exists.
    pub(in crate::world) fn road_component(&self, n: NodeId) -> Option<u32> {
        self.road_component.get(n.0 as usize).copied()
    }

    /// [sweep-sim] Component id of a road node over streets alone.
    pub(in crate::world) fn drive_component(&self, n: NodeId) -> Option<u32> {
        self.drive_component.get(n.0 as usize).copied()
    }

    /// Take every train off the line; its passengers stand where it was
    /// and decide again. [freight] Goods aboard go back out of town, first
    /// in the queue for the next freight train (or by road, should their
    /// yard no longer work: `drain_stranded_rail_imports`).
    pub(in crate::world) fn clear_trains(&mut self) {
        let trains: Vec<Train> = self.rail.trains.drain().map(|(_, t)| t).collect();
        let since = self.clock.tick.saturating_sub(crate::rail::FREIGHT_HEADWAY);
        for t in trains {
            self.rail.orders.extend(t.cargo.iter().map(|c| crate::rail::RailOrder { cargo: *c, since }));
            let pos = t.head();
            for p in t.passengers {
                if let Some(c) = self.citizens.get_mut(p) {
                    c.transit = None;
                }
                self.strand_driver(p, pos);
            }
        }
    }
}
