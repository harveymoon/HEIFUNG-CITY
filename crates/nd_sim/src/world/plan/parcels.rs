//! Parcels: the zoning painted onto them, and lots cut from them.

use super::*;

impl World {
    /// Land use of every parcel (by index into `parcels`) under the
    /// effective plan: the master with the active project applied. Kept
    /// current with every plan change.
    pub fn planned_zoning(&self) -> &[Option<LandUse>] {
        if self.planned.len() == self.parcels.len() {
            &self.planned
        } else {
            &[]
        }
    }

    pub(in crate::world) fn refresh_planned_zoning(&mut self) {
        let z: ParcelZoning = parcel_zoning(&self.parcels, self.effective_plan());
        self.planned = z.into_iter().map(|o| o.map(|(l, _)| l)).collect();
    }

    /// Paint parcels (indices into `parcels`) with a land use, or erase
    /// them back to unzoned with `None`. Only parcels that accept the use
    /// and are not already planned as it are painted (erasing, only zoned
    /// ones). With `stroke` naming the paint gesture of a stroke still
    /// being dragged, the parcels join it and its step is amended, so one
    /// stroke is one undo. Returns the stroke's gesture (None when nothing
    /// was painted and there was no stroke) and how many parcels changed.
    pub fn paint_parcels(&mut self, ids: &[usize], land_use: Option<LandUse>, stroke: Option<GestureId>) -> (Option<GestureId>, usize) {
        self.paint_parcels_with(ids, land_use, None, stroke)
    }

    /// [`World::paint_parcels`] that also sets the industry sub-zone of the
    /// painted ground (`industry`: an industry kind key, or "auto"), applied
    /// on implement. With a sub-zone, parcels already planned industrial are
    /// painted again so their sub-zone changes.
    pub fn paint_parcels_with(&mut self, ids: &[usize], land_use: Option<LandUse>, industry: Option<&str>, stroke: Option<GestureId>) -> (Option<GestureId>, usize) {
        // [r4-leisure] Commercial with the leisure sub-zone is leisure land.
        let (land_use, industry) = commercial_paint(land_use, industry);
        // [waterfront] A park may be painted as a public beach (its
        // sub-zone), on parcels that run down to the water.
        let beach = land_use == Some(LandUse::Park) && industry == Some(crate::shore::BEACH_SUBZONE);
        // [r19-nature] Or as a nature park, on any park ground.
        // [r34-wild] A National Park is a nature park too.
        let nature = land_use == Some(LandUse::Park) && (industry == Some(crate::nature_park::NATURE_SUBZONE) || industry == Some(crate::wild::NATIONAL_SUBZONE));
        let industry = industry
            .filter(|k| land_use == Some(LandUse::Industrial) || (beach && *k == crate::shore::BEACH_SUBZONE) || (nature && (*k == crate::nature_park::NATURE_SUBZONE || *k == crate::wild::NATIONAL_SUBZONE)) || (land_use == Some(LandUse::Commercial) && crate::commercial::CommercialSub::is_choice(k)))
            .map(str::to_string);
        // Plain park over a beach turns it back into a park.
        let mut beaches_now = if land_use == Some(LandUse::Park) && !beach { self.planned_beaches() } else { Vec::new() };
        // [r19-nature] (and over a nature park; a nature park over a park)
        if land_use == Some(LandUse::Park) && !nature {
            let natures = self.planned_natures();
            beaches_now.resize(natures.len().max(beaches_now.len()), false);
            for (b, n) in beaches_now.iter_mut().zip(natures) {
                *b |= n;
            }
        }
        let planned = self.planned_zoning();
        let mut keys: Vec<ParcelKey> = Vec::new();
        let mut short: Vec<usize> = Vec::new();
        // [r19-fix4] (NR4) The plan's beaches, worked out once for the step.
        let mut beaches_b: Option<Vec<bool>> = None;
        for &i in ids {
            let Some(p) = self.parcels.parcels.get(i) else { continue };
            let now = planned.get(i).copied().flatten();
            let allowed = if beach { self.beach_refusal_with(i, &mut beaches_b).is_none() } else { self.parcel_refusal(i, land_use).is_none() };
            let wanted = allowed
                && match land_use {
                    Some(lu) => now != Some(lu) || industry.is_some() || beaches_now.get(i).copied().unwrap_or(false),
                    None => now.is_some(),
                };
            if wanted {
                keys.push(p.key);
            } else if beach && !allowed {
                short.push(i);
            }
        }
        // [r19-beach] (BF1) A sliver between two beaches painted in the
        // same stroke: a beach too.
        if beach && !short.is_empty() && !keys.is_empty() {
            let planned_b = beaches_b.take().unwrap_or_else(|| self.planned_beaches());
            let painted: std::collections::HashSet<ParcelKey> = keys.iter().copied().collect();
            for i in short {
                let p = &self.parcels.parcels[i];
                if self.parcel_refusal(i, land_use).is_none() && self.beach_bridges(i, &|j| planned_b.get(j).copied().unwrap_or(false) || painted.contains(&self.parcels.parcels[j].key)) {
                    keys.push(p.key);
                }
            }
        }
        keys.sort();
        keys.dedup();
        if keys.is_empty() {
            return (stroke, 0);
        }
        let n = keys.len();
        if let Some(id) = stroke {
            if let Some(Gesture::ParcelZone { parcels: mut have, land_use: l, industry: ind }) = self.gesture(id) {
                if l == land_use && ind == industry {
                    let before = have.len();
                    have.extend(keys);
                    have.sort();
                    have.dedup();
                    // Parcels the stroke already holds are not news.
                    let added = have.len() - before;
                    if added > 0 {
                        self.set_gesture(id, Gesture::ParcelZone { parcels: have, land_use, industry }, false);
                    }
                    return (Some(id), added);
                }
            }
        }
        let id = self.add_gesture(Gesture::ParcelZone { parcels: keys, land_use, industry });
        (Some(id), n)
    }

    /// A zone polygon, and with an industry sub-zone the same parcels
    /// painted with it, as one step (one undo).
    pub fn add_zone_gesture(&mut self, polygon: Vec<Vec2>, land_use: LandUse, industry: Option<&str>) -> GestureId {
        // [r4-leisure] Commercial with the leisure sub-zone is leisure land.
        let (lu, industry) = commercial_paint(Some(land_use), industry);
        let land_use = lu.unwrap_or(land_use);
        let zone = GestureId(self.next_gesture);
        self.next_gesture += 1;
        let mut changes = vec![(zone, Some(Gesture::Zone { polygon: polygon.clone(), land_use }))];
        let subzoned = land_use == LandUse::Industrial || (land_use == LandUse::Commercial && industry.is_some_and(crate::commercial::CommercialSub::is_choice));
        if let (true, Some(ind)) = (subzoned, industry) {
            let mut keys: Vec<ParcelKey> = self.parcels.in_polygon(&polygon).into_iter().filter(|&i| self.parcel_refusal(i, Some(land_use)).is_none()).map(|i| self.parcels.parcels[i].key).collect();
            keys.sort();
            if !keys.is_empty() {
                let id = GestureId(self.next_gesture);
                self.next_gesture += 1;
                changes.push((id, Some(Gesture::ParcelZone { parcels: keys, land_use: Some(land_use), industry: Some(ind.to_string()) })));
            }
        }
        // [r19-nature] A nature park drawn as a polygon: its parcels.
        if land_use == LandUse::Park && (industry == Some(crate::nature_park::NATURE_SUBZONE) || industry == Some(crate::wild::NATIONAL_SUBZONE)) {
            let sub = industry.unwrap_or(crate::nature_park::NATURE_SUBZONE);
            let mut keys: Vec<ParcelKey> = self.parcels.in_polygon(&polygon).into_iter().filter(|&i| self.parcel_refusal(i, Some(LandUse::Park)).is_none()).map(|i| self.parcels.parcels[i].key).collect();
            keys.sort();
            if !keys.is_empty() {
                let id = GestureId(self.next_gesture);
                self.next_gesture += 1;
                changes.push((id, Some(Gesture::ParcelZone { parcels: keys, land_use: Some(land_use), industry: Some(sub.to_string()) })));
            }
        }
        // [waterfront] A beach drawn as a polygon: its parcels on the water.
        if land_use == LandUse::Park && industry == Some(crate::shore::BEACH_SUBZONE) {
            let mut beaches_p: Option<Vec<bool>> = None;
            let mut keys: Vec<ParcelKey> = self.parcels.in_polygon(&polygon).into_iter().filter(|&i| self.beach_refusal_with(i, &mut beaches_p).is_none()).map(|i| self.parcels.parcels[i].key).collect();
            keys.sort();
            if !keys.is_empty() {
                let id = GestureId(self.next_gesture);
                self.next_gesture += 1;
                changes.push((id, Some(Gesture::ParcelZone { parcels: keys, land_use: Some(land_use), industry: Some(crate::shore::BEACH_SUBZONE.to_string()) })));
            }
        }
        self.edit_project(|p| p.push_many(changes));
        zone
    }

    /// After an implement: the industry sub-zones the project's strokes
    /// painted, one bias per connected patch of their parcels, oldest
    /// stroke first so the newest wins.
    pub(super) fn apply_industry_strokes(&mut self, project: &Project) {
        let touched: std::collections::BTreeSet<GestureId> = project.touched().collect();
        let mut patches: Vec<(Vec<Vec2>, String)> = Vec::new();
        // [r4-leisure] and the commercial sub-zones, the same way
        let mut shops: Vec<(Vec<Vec2>, String)> = Vec::new();
        for id in touched {
            let (out, kind) = match self.master.gestures.get(&id) {
                Some(Gesture::ParcelZone { parcels, land_use: Some(LandUse::Industrial), industry: Some(kind) }) => ((&mut patches, parcels), kind),
                Some(Gesture::ParcelZone { parcels, land_use: Some(LandUse::Commercial), industry: Some(kind) }) => ((&mut shops, parcels), kind),
                _ => continue,
            };
            let (out, parcels) = out;
            let polys: Vec<Vec<Vec2>> = parcels.iter().filter_map(|k| self.parcels.find(k)).map(|i| self.parcels.parcels[i].polygon.clone()).collect();
            for outline in crate::zoning::union_outlines(&polys) {
                out.push((outline, kind.clone()));
            }
        }
        for (outline, kind) in patches {
            self.apply_industry_choice(outline, &kind);
        }
        for (outline, kind) in shops {
            self.apply_commercial_choice(outline, &kind);
        }
    }

    /// The square parcels are cut in, the water and the shore reach.
    pub(super) fn cut_inputs(&self) -> (crate::zoning::WaterMask, Option<(Vec2, Vec2)>, Option<f32>) {
        let water = self.water_mask();
        // [island-lots] The square grows to take in streets drawn past the
        // configured one (an island off the coast): parcels used to be cut
        // off at `half_extent`, so such a road had no land to zone at all.
        let h = self.parcel_half();
        // [waterfront] Down to the water along roads near it (cities since).
        let shore = self.shore.reach_water.then_some(crate::zoning::SHORE_REACH);
        (water, Some((Vec2::splat(-h), Vec2::splat(h))), shore)
    }

    /// [island-lots] Hillsides are graded (terraced lot by lot); only
    /// cliffs and water are rough.
    fn mark_rough(&self, p: &mut Parcel) {
        if !self.landscape.is_flat() {
            let ground = self.landscape.lot_ground(&p.polygon, p.center);
            p.rough_why = match ground {
                crate::landscape::LotGround::Problem(why) => Some(why),
                _ => None,
            };
            p.rough = p.rough_why.is_some();
            p.hillside = ground == crate::landscape::LotGround::Hillside;
        }
    }

    /// The parcels the city has, less those under a station, yard or dock
    /// footprint.
    /// [p1-sim] Those under a raised road's low deck or its columns are
    /// marked (`mark_under_decks`).
    fn published_parcels(&self, raw: Vec<Parcel>) -> Vec<Parcel> {
        // [r4-tiles] Only on the city's land: none in a tile not bought.
        let raw: Vec<Parcel> = if self.landscape.is_grown() { raw.into_iter().filter(|p| self.landscape.owns(p.center)).collect() } else { raw };
        let footprints = self.structure_footprints();
        let mut out: Vec<Parcel> = if footprints.is_empty() {
            raw
        } else {
            raw.into_iter().filter(|p| !footprints.iter().any(|fp| point_in_polygon(p.center, fp) || polygons_overlap(&shrink_about_centroid(fp, 0.995), &p.polygon))).collect()
        };
        self.mark_under_decks(&mut out);
        out
    }

    /// [stable-parcels] Cut the parcels for today's roads where they
    /// changed since the last cut (`zoning::recut_parcels`), keeping every
    /// other parcel exactly as it was and leaving the `locked` ground (lots
    /// under the player's buildings) whole: rough ground marked, nothing
    /// under a station, yard or dock footprint.
    pub(super) fn cut_parcels(&mut self, locked: &[Vec<Vec2>]) -> Vec<Parcel> {
        let (water, clip, shore) = crate::prof!("cut.inputs", self.cut_inputs());
        // Where something stands (the lots as they were): a whole chunk is
        // not recut under a building far from the works.
        let mut built: Vec<Vec2> = self.lots.values().filter(|l| l.building.is_some()).map(|l| l.center).collect();
        built.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        let mut cut = crate::prof!("cut.recut", crate::zoning::recut_parcels(&self.parcel_cut.raw, &self.parcel_cut.basis, &self.roads, &water, clip, shore, locked, &built));
        for (p, kept) in cut.parcels.iter_mut().zip(&cut.kept) {
            if !*kept {
                self.mark_rough(p);
            }
        }
        let recut_some = cut.kept.iter().any(|k| !k);
        // [r26-backlots] New parcels with a sliver under a low deck are cut
        // free of it here, before they are kept (and saved): never on a load.
        let loading = self.parcel_cut.loading;
        if !loading {
            let fresh: Vec<bool> = cut.kept.iter().map(|k| !k).collect();
            self.clip_fresh_under_decks(&mut cut.parcels, &fresh);
        }
        self.parcel_cut = crate::zoning::ParcelCut { raw: cut.parcels.clone(), basis: cut.basis, saved: Vec::new(), recut_some, loading };
        self.published_parcels(cut.parcels)
    }

    /// The parcels after a load: the saved outlines made into parcels
    /// again, or (a save from before they were saved) a full cut.
    fn restore_parcels(&mut self) -> Vec<Parcel> {
        let (water, clip, shore) = self.cut_inputs();
        let saved = std::mem::take(&mut self.parcel_cut.saved);
        let mut raw = if saved.is_empty() {
            let cut = crate::prof!("cut.generate", crate::zoning::generate_parcels_with(&self.roads, &water, clip, shore));
            // [parcel-size] Slivers, scraps and huge pieces nothing stands
            // on are tidied now; under the lots nothing changes.
            let grid = LotGrid::new(&self.lots);
            let free: Vec<bool> = cut.iter().map(|p| !grid.near(p.center, 0.0).into_iter().any(|id| self.lots[id].contains(p.center))).collect();
            crate::zoning::tidy_free_parcels(cut, &free, &self.roads, &water)
        } else {
            crate::zoning::parcels_from_outlines(&saved, &self.roads, &water)
        };
        for p in &mut raw {
            self.mark_rough(p);
        }
        let basis = crate::zoning::CutBasis::of(&self.roads, &water, clip, shore);
        self.parcel_cut = crate::zoning::ParcelCut { raw: raw.clone(), basis, saved: Vec::new(), recut_some: false, loading: self.parcel_cut.loading };
        self.published_parcels(raw)
    }

    /// Parcels for a load (saved, else cut afresh) tied to the saved lot
    /// holding each centre: lots are saved, parcels were derived.
    pub(in crate::world) fn recut_parcels(&mut self) {
        let parcels = self.restore_parcels();
        self.parcels = ParcelMap::new(parcels, self.parcels.version + 1);
        let grid = LotGrid::new(&self.lots);
        for p in &mut self.parcels.parcels {
            let hit = grid.near(p.center, 0.0).into_iter().find(|&id| {
                let l = &self.lots[id];
                self.zones.contains_key(l.zone) && l.contains(p.center)
            });
            if let Some(id) = hit {
                p.lot = Some(id);
                p.land_use = Some(self.lots[id].land_use);
            }
        }
        self.refresh_planned_zoning();
    }

    /// [r46-estates] The ground inside `site` laid out anew: the parcels
    /// and empty lots whose middles lie in it go, and each of `plots` (which
    /// together cover it; its outline and the way its building looks at its
    /// street) is a parcel and a lot of `land_use`, painted in
    /// the master plan like any other, so a rebuild keeps them. Returns the
    /// new lots in the order of `plots`; `None`, with nothing changed, where
    /// one of them could not be a lot people and vans get to from the
    /// street, or something still stands there.
    pub(in crate::world) fn replat(&mut self, site: &[Vec2], plots: &[(Vec<Vec2>, Vec2)], land_use: LandUse) -> Option<Vec<LotId>> {
        let bounds = crate::geom::bounds(site);
        let within = |c: Vec2| crate::geom::boxes_overlap(bounds, (c, c), 0.5) && point_in_polygon(c, site);
        let old: Vec<LotId> = self.lots.iter().filter(|(_, l)| within(l.center)).map(|(id, _)| id).collect();
        if old.iter().any(|id| self.lots[*id].building.is_some()) {
            return None;
        }
        let (water, _, _) = self.cut_inputs();
        let outlines: Vec<Vec<Vec2>> = plots.iter().map(|p| p.0.clone()).collect();
        let mut fresh = crate::zoning::parcels_from_outlines(&outlines, &self.roads, &water);
        let mut lots: Vec<Lot> = plots.iter().filter_map(|(p, toward)| self.estate_lot(p, land_use, *toward).ok()).collect();
        if fresh.len() != plots.len() || lots.len() != plots.len() {
            return None;
        }
        for p in &mut fresh {
            self.mark_rough(p);
        }
        for id in &old {
            self.lots.remove(*id);
        }
        self.parcel_cut.raw.retain(|p| !within(p.center));
        self.parcel_cut.raw.extend(fresh.iter().cloned());
        let mut published = std::mem::take(&mut self.parcels);
        published.parcels.retain(|p| !within(p.center));
        let zone = self.zones.insert(Zone { polygon: site.to_vec(), land_use });
        let ids: Vec<LotId> = lots
            .drain(..)
            .map(|mut l| {
                l.zone = zone;
                self.lots.insert(l)
            })
            .collect();
        let keys: Vec<ParcelKey> = fresh.iter().map(|p| p.key).collect();
        for (p, id) in fresh.iter_mut().zip(&ids) {
            p.lot = Some(*id);
            p.land_use = Some(land_use);
        }
        published.parcels.extend(fresh);
        self.parcels = ParcelMap::new(published.parcels, published.version + 1);
        let stroke = GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.master.gestures.insert(stroke, Gesture::ParcelZone { parcels: keys, land_use: Some(land_use), industry: None });
        self.plan_changed();
        self.rebuild_walk();
        self.events.push(SimEvent::LotsChanged);
        Some(ids)
    }

    /// [r46-estates] The lot `plot` would be (not in the world yet) for a
    /// building that looks `toward` its street, if people and vans get to it
    /// from there and it can be built on; else why not.
    pub(in crate::world) fn estate_lot(&self, plot: &[Vec2], land_use: LandUse, toward: Vec2) -> Result<Lot, &'static str> {
        let l = crate::zoning::make_laid_lot(land_use, plot.to_vec(), inner_center(plot), toward, &self.roads).ok_or("no plot at all")?;
        if !l.usable() {
            return Err("too little of a street in front");
        }
        if !l.car_access() {
            return Err("no way in for a van");
        }
        match self.landscape.lot_ground(&l.polygon, l.center) {
            crate::landscape::LotGround::Level => {}
            crate::landscape::LotGround::Hillside => return Err("on a hillside"),
            crate::landscape::LotGround::Problem(why) => return Err(why),
        }
        if self.under_facility(l.center) { Err("under something the city runs") } else { Ok(l) }
    }

    /// [r15-lots] (F1) Why lot `id` is landlocked, in words (None when it
    /// is not): its ground, no way at its edge, or its shape.
    pub fn lot_landlocked_why(&self, id: LotId) -> Option<&'static str> {
        let l = self.lots.get(id).filter(|l| l.landlocked)?;
        if let Some(g) = self.landscape.lot_ground_problem(&l.polygon, l.center) {
            return Some(g);
        }
        Some(match crate::zoning::landlocked_why(l.land_use, &l.polygon, &self.roads) {
            Some("no_frontage") => "backland: no street or path along any edge",
            Some("sharp_corner") => "a sharp inward corner: no building fits",
            Some("sliver") => "a sliver: too thin to build on",
            Some("narrow") => "under 8 m across",
            _ => "rough ground",
        })
    }

    /// [r15-lots] (F1) Empty landlocked lots judged again by today's rules
    /// (a save keeps its lots as they were judged; only a rebuild judged
    /// them again): a lot that was dead for its outline's crumbs, with a
    /// street at its front, is a lot to build on, and backland with no
    /// way at its edge loses the car access it never had. Rough ground
    /// stays rough. Returns how many came back to use.
    pub(in crate::world) fn rejudge_lots(&mut self) -> usize {
        // [r19-nature] A park lot too steep to level is a nature park now:
        // judged again too (it lies on the hillside as it is).
        let steep_park = |l: &Lot| l.land_use == LandUse::Park && !l.shore.beach && super::super::nature_park::too_steep_to_level(&self.landscape, l);
        let ids: Vec<LotId> = self.lots.iter().filter(|(_, l)| l.landlocked && l.building.is_none() && (l.park.is_none() || steep_park(l)) && l.polygon.len() >= 3).map(|(id, _)| id).collect();
        let mut freed = 0;
        for id in ids {
            let l = &self.lots[id];
            let Some(fresh) = make_lot(l.zone, l.land_use, l.polygon.clone(), l.center, &self.roads) else { continue };
            let rough = !steep_park(l) && (self.parcels.parcels.iter().any(|p| p.lot == Some(id) && p.rough) || self.landscape.lot_ground_problem(&l.polygon, l.center).is_some());
            let lot = &mut self.lots[id];
            if fresh.landlocked || rough {
                if fresh.car_segment.is_none() {
                    lot.car_segment = None;
                }
                continue;
            }
            lot.polygon = fresh.polygon;
            lot.corners = fresh.corners;
            lot.front_edge = fresh.front_edge;
            lot.front_dir = fresh.front_dir;
            lot.front_segment = fresh.front_segment;
            lot.front_t = fresh.front_t;
            lot.access_node = fresh.access_node;
            lot.car_segment = fresh.car_segment;
            lot.car_point = fresh.car_point;
            lot.landlocked = false;
            freed += 1;
        }
        freed
    }

    /// Parcels from the roads, zoning from the master plan, a lot for every
    /// zoned parcel (or run of joined parcels). Zone polygons keep their
    /// zone; painted lots get a zone of their own outline.
    ///
    /// [stable-parcels] `self.lots` holds the old lots when this is called.
    /// With `keep_lots`, a lot whose parcels all came through the recut
    /// unchanged and are still planned for its use stays exactly as it is,
    /// under the same id with its building on it; only the rest are cut
    /// and joined again. `locked` are the lots under city buildings: their
    /// ground is never recut or reshaped (the parcels round them stop at
    /// their outline); each stays the one Civic lot it is, with a zone of
    /// its own, out of the zoning until the building is bulldozed (returned,
    /// unless a road now runs over it or it fronts no way at all). `parks`
    /// are lots with a park: their parcels stay park only where the plan
    /// leaves them unzoned (a park rezoned for building is left for
    /// development to clear).
    ///
    /// [r25-keep] (PT30-13) `hold` are the lots under every other standing
    /// building (`lots_to_hold`): each stays under its id with its outline
    /// (less a strip a widened street took) and its building, whatever the
    /// recut did round it and whatever the plan zones it now. One the plan
    /// zones for another use keeps its building's use while it stands and
    /// is noted in `estate.rezoned`.
    pub(super) fn build_lots_from_parcels(&mut self, locked: &[LotId], parks: &[Vec<Vec2>], keep_lots: bool, hold: &super::rebuild::HeldLots) -> Vec<LotId> {
        let old_parcels = std::mem::take(&mut self.parcels);
        let pins: Vec<Vec<Vec2>> = locked.iter().filter_map(|id| self.lots.get(*id)).map(|l| l.polygon.clone()).collect();
        // [r25-keep] What a widened street left of a held lot is its lot.
        for (id, rest) in &hold.trimmed {
            if let Some(l) = self.lots.get_mut(*id) {
                l.center = inner_center(rest);
                l.polygon = rest.clone();
            }
        }
        let mut cut_round = pins.clone();
        if hold.pin_all {
            cut_round.extend(hold.lots.iter().filter_map(|id| self.lots.get(*id)).map(|l| l.polygon.clone()));
        } else {
            cut_round.extend(hold.near.iter().filter_map(|id| self.lots.get(*id)).map(|l| l.polygon.clone()));
        }
        let parcels = crate::prof!("bl.cut", self.cut_parcels(&cut_round));
        self.parcels = ParcelMap::new(parcels, old_parcels.version + 1);
        if self.parcel_cut.recut_some {
            self.rebase_painted_parcels();
        }
        self.zones.clear();
        let mut zoning = crate::prof!("bl.zoning", parcel_zoning(&self.parcels, &self.master));
        // [free-placement] Ground under the city's own buildings is not the
        // zone's, whatever zoning was painted or drawn over it since: those
        // parcels change only once the building is bulldozed.
        #[cfg(feature = "profile")]
        let _part = crate::prof::Guard::new("bl.pins");
        let mut pinned_to: Vec<Option<usize>> = vec![None; zoning.len()];
        // [r38-edit] (Each outline with its box: a center outside it, half
        // a meter out, is not in the outline.)
        fn boxed(polys: &[Vec<Vec2>]) -> Vec<(&[Vec2], (Vec2, Vec2))> {
            polys.iter().map(|p| (p.as_slice(), crate::geom::bounds(p))).collect()
        }
        let within = |c: Vec2, (poly, b): &(&[Vec2], (Vec2, Vec2))| crate::geom::boxes_overlap(*b, (c, c), 0.5) && point_in_polygon(c, poly);
        let (pin_boxes, park_boxes) = (boxed(&pins), boxed(parks));
        for (i, z) in zoning.iter_mut().enumerate() {
            let c = self.parcels.parcels[i].center;
            if let Some(k) = pin_boxes.iter().position(|p| within(c, p)) {
                pinned_to[i] = Some(k);
                *z = None;
            } else if z.is_none() && park_boxes.iter().any(|p| within(c, p)) {
                *z = Some((LandUse::Park, GestureId(u64::MAX)));
            }
        }
        // [r25-keep] The held lot each parcel lies in.
        let mut held_to: Vec<Option<LotId>> = vec![None; zoning.len()];
        if !hold.lots.is_empty() {
            let grid = LotGrid::new(&self.lots);
            for (i, h) in held_to.iter_mut().enumerate() {
                if pinned_to[i].is_some() {
                    continue;
                }
                let c = self.parcels.parcels[i].center;
                *h = grid.near(c, 0.0).into_iter().filter(|id| hold.lots.contains(id) && self.lots[*id].contains(c)).min();
            }
        }
        #[cfg(feature = "profile")]
        drop(_part);
        #[cfg(feature = "profile")]
        let _part = crate::prof::Guard::new("bl.keep");
        // Zones newest first, as they always were listed.
        let zones: Vec<(GestureId, Vec<Vec2>, LandUse)> = self.master.zones().map(|(id, p, lu)| (id, p.to_vec(), lu)).collect();
        let mut zone_of: HashMap<GestureId, ZoneId> = HashMap::new();
        for (gid, polygon, land_use) in zones.into_iter().rev() {
            zone_of.insert(gid, self.zones.insert(Zone { polygon, land_use }));
        }
        // [stable-parcels] Which old lot each unchanged parcel was part of,
        // and which old lots kept every parcel they had.
        let mut keep: Vec<LotId> = Vec::new();
        let mut members_of: HashMap<LotId, Vec<usize>> = HashMap::new();
        if keep_lots {
            let old_by_key: HashMap<ParcelKey, usize> = old_parcels.parcels.iter().enumerate().map(|(i, p)| (p.key, i)).collect();
            let mut old_count: HashMap<LotId, usize> = HashMap::new();
            for p in &old_parcels.parcels {
                if let Some(l) = p.lot {
                    *old_count.entry(l).or_default() += 1;
                }
            }
            for (i, p) in self.parcels.parcels.iter().enumerate() {
                let Some(&j) = old_by_key.get(&p.key) else { continue };
                let o = &old_parcels.parcels[j];
                if let Some(l) = o.lot.filter(|_| o.polygon == p.polygon) {
                    members_of.entry(l).or_default().push(i);
                }
            }
            let mut ids: Vec<LotId> = members_of.keys().copied().collect();
            ids.sort();
            // [fix/roads-tools] Backland zoned for a use that takes it in
            // (flag G5), not part of a usable lot yet: the empty lots of
            // that use beside it are cut again so it can be folded into
            // one (a kept lot is out of the joining).
            let old_members: std::collections::HashSet<usize> = members_of.values().flatten().copied().collect();
            let in_old_lot = |i: usize| old_members.contains(&i);
            let wanting: Vec<(usize, LandUse)> = (0..zoning.len())
                .filter_map(|i| {
                    let (lu, _) = zoning[i]?;
                    let p = &self.parcels.parcels[i];
                    (lu != LandUse::Park && lu.takes_backland() && !p.path_frontage && !p.rough && pinned_to[i].is_none() && held_to[i].is_none() && !in_old_lot(i)).then_some((i, lu))
                })
                .collect();
            let refold = |l: &Lot| {
                if l.building.is_some() || l.land_use == LandUse::Park || !l.land_use.takes_backland() {
                    return false;
                }
                // [land-assembly] Backland that is a lot of its own stays one
                // (a company in front may join it to its site).
                if l.landlocked {
                    return false;
                }
                if wanting.is_empty() {
                    return false;
                }
                let bl = crate::geom::bounds(&l.polygon);
                wanting.iter().any(|&(i, lu)| lu == l.land_use && crate::geom::boxes_overlap(bl, crate::geom::bounds(&self.parcels.parcels[i].polygon), 0.5))
            };
            for lid in ids {
                let m = &members_of[&lid];
                let Some(l) = self.lots.get(lid) else { continue };
                if locked.contains(&lid) || old_count.get(&lid) != Some(&m.len()) {
                    continue;
                }
                if refold(l) {
                    continue;
                }
                if m.iter().all(|&i| pinned_to[i].is_none() && held_to[i].is_none_or(|h| h == lid) && zoning[i].is_some_and(|(lu, _)| lu == l.land_use)) {
                    keep.push(lid);
                }
            }
        }
        #[cfg(feature = "profile")]
        drop(_part);
        #[cfg(feature = "profile")]
        let _part = crate::prof::Guard::new("bl.held");
        // Everything else goes; the kept lots, the held and the locked
        // ones stay.
        self.lots.retain(|id, _| keep.binary_search(&id).is_ok() || locked.contains(&id) || hold.lots.contains(&id));
        let mut done = vec![false; zoning.len()];
        // [r25-keep] The held lots the recut or the zoning touched: as
        // they are, on the new roads; the parcels in them are theirs.
        let mut rezoned: BTreeMap<LotId, LandUse> = BTreeMap::new();
        {
            let mut inside: HashMap<LotId, Vec<usize>> = HashMap::new();
            for (i, h) in held_to.iter().enumerate() {
                if let Some(l) = h {
                    inside.entry(*l).or_default().push(i);
                }
            }
            for &lid in hold.lots.iter().filter(|id| keep.binary_search(id).is_err()) {
                let Some(l) = self.lots.get(lid) else { continue };
                let m = inside.remove(&lid).unwrap_or_default();
                let planned = m.iter().find_map(|&i| zoning[i]);
                let (mut lu, was) = (l.land_use, l.landlocked);
                // A park is open ground: it takes the new zone at once and
                // stands until building begins on it (as it always did).
                if lu == LandUse::Park {
                    lu = planned.map_or(lu, |(p, _)| p);
                }
                let zid = match planned.filter(|(p, _)| *p == lu).and_then(|(_, gid)| zone_of.get(&gid)) {
                    Some(z) => *z,
                    None => self.zones.insert(Zone { polygon: l.polygon.clone(), land_use: lu }),
                };
                if let Some((to, _)) = planned.filter(|(p, _)| *p != lu) {
                    rezoned.insert(lid, to);
                }
                let roads = &self.roads;
                let lot = &mut self.lots[lid];
                lot.zone = zid;
                lot.land_use = lu;
                refresh_lot_roads(lot, roads, false);
                // A building stands on it: no worse than it was judged.
                lot.landlocked = was;
                for &k in &m {
                    let p = &mut self.parcels.parcels[k];
                    p.lot = Some(lid);
                    p.land_use = Some(lu);
                    done[k] = true;
                }
            }
        }
        // The note of when each was rezoned stays while it still is.
        // The day as the game shows it (day 1 is the first).
        let day = self.clock.day() + 1;
        let before = std::mem::take(&mut self.estate.rezoned);
        for (lid, to) in rezoned {
            let since = before.get(&lid).filter(|r| r.to == to).map_or(day, |r| r.day);
            self.estate.rezoned.insert(lid, crate::estate::Rezoned { to, day: since });
        }
        // [r38-edit] The kept lots on the new roads, on a few threads.
        let (lots, roads) = (&self.lots, &self.roads);
        let on_roads = crate::par::runs(&keep, 8, 64, |ids| ids.iter().map(|id| lot_on_roads(&lots[*id], roads, false)).collect());
        for (&lid, fresh) in keep.iter().zip(on_roads) {
            let m = members_of[&lid].clone();
            let first = *m.iter().min().expect("not empty");
            let Some((lu, gid)) = zoning[first] else { continue };
            let zid = match zone_of.get(&gid) {
                Some(z) => *z,
                None => self.zones.insert(Zone { polygon: self.lots[lid].polygon.clone(), land_use: lu }),
            };
            let rough = m.iter().any(|&k| self.parcels.parcels[k].rough);
            let lot = &mut self.lots[lid];
            lot.zone = zid;
            take_lot_roads(lot, fresh);
            lot.landlocked |= rough;
            for &k in &m {
                let p = &mut self.parcels.parcels[k];
                p.lot = Some(lid);
                p.land_use = Some(lu);
                done[k] = true;
            }
        }
        #[cfg(feature = "profile")]
        drop(_part);
        #[cfg(feature = "profile")]
        let _part = crate::prof::Guard::new("bl.join");
        // [waterfront] Unzoned backland between a lot and the water: a lot
        // in front of it takes it in, so waterfront lots (and beaches) run
        // the whole way down to the shore.
        let shore_back: Vec<usize> = (0..zoning.len())
            .filter(|&i| {
                let p = &self.parcels.parcels[i];
                zoning[i].is_none() && pinned_to[i].is_none() && held_to[i].is_none() && !p.path_frontage && !p.rough && p.water_frontage >= crate::zoning::LotShore::MIN_FRONTAGE
            })
            .collect();
        let mut shore_taken = vec![false; shore_back.len()];
        // [land-assembly] Backland painted with no lot in front to take it
        // in is a landlocked lot of its own (flag G5 left it unzoned).
        for lu in LandUse::ALL {
            let members: Vec<usize> = (0..zoning.len()).filter(|&i| !done[i] && zoning[i].is_some_and(|(l, _)| l == lu)).collect();
            if members.is_empty() {
                continue;
            }
            let polys: Vec<Vec<Vec2>> = members.iter().map(|&i| self.parcels.parcels[i].polygon.clone()).collect();
            for (idx, poly) in join_parcels(&polys, lu, &self.roads) {
                let first = members[idx[0]];
                let Some((_, gid)) = zoning[first] else { continue };
                let (poly, shore) = self.reach_the_water(poly, &shore_back, &mut shore_taken);
                let center = if idx.len() == 1 && shore.is_empty() { self.parcels.parcels[first].center } else { inner_center(&poly) };
                let zid = match zone_of.get(&gid) {
                    Some(z) => *z,
                    None => self.zones.insert(Zone { polygon: poly.clone(), land_use: lu }),
                };
                let Some(mut lot) = make_lot(zid, lu, poly, center, &self.roads) else { continue };
                if idx.iter().any(|&k| self.parcels.parcels[members[k]].rough) {
                    lot.landlocked = true;
                }
                let id = self.lots.insert(lot);
                for &k in &idx {
                    let p = &mut self.parcels.parcels[members[k]];
                    p.lot = Some(id);
                    p.land_use = Some(lu);
                }
                for &k in &shore {
                    let p = &mut self.parcels.parcels[k];
                    p.lot = Some(id);
                    p.land_use = Some(lu);
                }
            }
        }
        #[cfg(feature = "profile")]
        drop(_part);
        crate::prof_scope!("bl.city");
        // [free-placement] [stable-parcels] The city's lots stay as they
        // are, outline and all; only what hangs off the roads is refreshed.
        let mut pinned = Vec::new();
        for (k, &lid) in locked.iter().enumerate() {
            let Some(lot) = self.lots.get(lid) else { continue };
            // A street or track run over it (widened, or an older save's
            // lot cut before the road was): what is left, if enough is.
            if crate::zoning::corridor_over(&lot.polygon, &self.roads) {
                if let Some(rest) = crate::zoning::trim_corridors(&lot.polygon, &self.roads) {
                    let l = &mut self.lots[lid];
                    l.center = inner_center(&rest);
                    l.polygon = rest;
                }
            }
            let lot = &self.lots[lid];
            if crate::zoning::corridor_over(&lot.polygon, &self.roads) || !crate::zoning::fronts_a_way(&lot.polygon, &self.roads) {
                // Taken by the works (a project refuses this for the city's
                // structures) or cut off from every way: the building
                // finds another lot below, or goes.
                self.lots.remove(lid);
                continue;
            }
            let members: Vec<usize> = (0..pinned_to.len()).filter(|&i| pinned_to[i] == Some(k)).collect();
            let zid = self.zones.insert(Zone { polygon: lot.polygon.clone(), land_use: LandUse::Civic });
            let rough = members.iter().any(|&i| self.parcels.parcels[i].rough);
            let roads = &self.roads;
            let lot = &mut self.lots[lid];
            lot.zone = zid;
            refresh_lot_roads(lot, roads, true);
            lot.landlocked |= rough;
            for &i in &members {
                let p = &mut self.parcels.parcels[i];
                p.lot = Some(lid);
                p.land_use = Some(LandUse::Civic);
            }
            pinned.push(lid);
        }
        crate::prof!("bl.planned", self.refresh_planned_zoning());
        pinned
    }

    /// [stable-parcels] After a recut, every paint stroke names the parcels
    /// it now paints: each key is found again (by itself, or by the old
    /// centre, `ParcelMap::find`) and replaced by the key of the parcel it
    /// found. Strokes made on different cuts then always name the same
    /// parcels, so a newer stroke (an unzoning) still wins over an older
    /// one wherever the works re-cut the ground under both; left on their
    /// old keys, each found its own pieces of the new parcels, and an old
    /// park's paint came back on a corner the unzoning's keys missed.
    fn rebase_painted_parcels(&mut self) {
        let parcels = &self.parcels;
        let rebase = |keys: &mut Vec<ParcelKey>| {
            let mut v: Vec<ParcelKey> = keys.iter().filter_map(|k| parcels.find(k)).map(|i| parcels.parcels[i].key).collect();
            v.sort();
            v.dedup();
            *keys = v;
        };
        for g in self.master.gestures.values_mut() {
            if let Gesture::ParcelZone { parcels: keys, .. } = g {
                rebase(keys);
            }
        }
        self.plan_changed();
    }

    /// [waterfront] A lot's outline with the unzoned backland parcels
    /// (`cands`, indices into the parcels; `taken` marks those used) that
    /// lie between it and the water joined on, while it stays one piece
    /// under the shore size cap; and the parcels it took.
    fn reach_the_water(&self, mut poly: Vec<Vec2>, cands: &[usize], taken: &mut [bool]) -> (Vec<Vec2>, Vec<usize>) {
        let mut took = Vec::new();
        if cands.is_empty() {
            return (poly, took);
        }
        for _ in 0..3 {
            let bounds = crate::geom::bounds(&poly);
            let mut grew = false;
            for (k, &i) in cands.iter().enumerate() {
                if taken[k] {
                    continue;
                }
                let p = &self.parcels.parcels[i];
                if !crate::geom::boxes_overlap(bounds, crate::geom::bounds(&p.polygon), 0.5) {
                    continue;
                }
                let Some(u) = crate::zoning::joined_outline(&[poly.clone(), p.polygon.clone()]) else { continue };
                let area = crate::geom::polygon_area(&u).abs();
                let shared = (crate::geom::perimeter(&poly) + crate::geom::perimeter(&p.polygon) - crate::geom::perimeter(&u)) * 0.5;
                // [r12-odd-lots] Under the shore cap for its shape: a deep
                // strip down to the water, not a squat block.
                if shared < 3.0 || area < (crate::geom::polygon_area(&poly).abs() + p.area) * 0.98 || area > crate::zoning::shore_cap(&u) {
                    continue;
                }
                poly = u;
                taken[k] = true;
                took.push(i);
                grew = true;
            }
            if !grew {
                break;
            }
        }
        (poly, took)
    }

    /// A parcel under one of the city's own structures (or a station or
    /// yard footprint): its zoning cannot change until the structure goes.
    pub fn parcel_holds_civic(&self, i: usize) -> bool {
        let Some(p) = self.parcels.parcels.get(i) else { return false };
        if self.under_facility(p.center) {
            return true;
        }
        // [review] The cheap test first: a lot under a city structure (few),
        // then whether it holds the parcel's centre.
        self.lots.values().any(|l| self.is_city_ground(l) && l.contains(p.center))
    }

    /// Why parcel `i` cannot be zoned `lu` (or unzoned, with None): a city
    /// structure standing on it, then the parcel's own rules
    /// (`Parcel::refusal`).
    pub fn parcel_refusal(&self, i: usize, lu: Option<LandUse>) -> Option<&'static str> {
        let p = self.parcels.parcels.get(i)?;
        if self.parcel_holds_civic(i) {
            return Some("a city building stands here: bulldoze it first");
        }
        let lu = lu?;
        if let Some(why) = p.refusal(lu) {
            return Some(why);
        }
        // [r34-offroad] Along a track in an upmarket district: nothing.
        if let Some(why) = self.track_refusal(i) {
            return Some(why);
        }
        // [land-assembly] Backland nothing in front takes in is zoned all the
        // same (Harvey 2026-10-15, replacing flag G5's refusal): a landlocked
        // lot, built on once a company on a road plot beside it joins it to
        // its site.
        None
    }

    /// [r4-hillside] Why the ground of parcel `i` limits what is zoned there,
    /// with the numbers (`Landscape::lot_ground_detail`): None unless it is
    /// a hillside or too steep to build on.
    pub fn parcel_ground_note(&self, i: usize) -> Option<String> {
        let p = self.parcels.parcels.get(i)?;
        if !(p.hillside || (p.rough && p.rough_why.is_some_and(|w| w.contains("cliff") || w.contains("drops")))) {
            return None;
        }
        self.landscape.lot_ground_detail(&p.polygon, p.center)
    }

    /// [island-lots] Why there is no parcel at `p` for the Zone tool to
    /// paint, in plain words; None where there is one, or on a street or
    /// path itself (the pointer is only between parcels).
    pub fn no_parcel_why(&self, p: Vec2) -> Option<&'static str> {
        self.no_parcel_why_cached(p, &crate::zoning::GapCache::default())
    }

    /// [r30-ringlots] [`Self::no_parcel_why`] with the gaps near the
    /// pointer kept in `cache` (the app's tool state: the Zone tool asks
    /// every frame, and the screen's world is a new copy after every batch
    /// of ticks).
    pub fn no_parcel_why_cached(&self, p: Vec2, cache: &crate::zoning::GapCache) -> Option<&'static str> {
        if self.parcels.at(p).is_some() {
            return None;
        }
        if !self.landscape.is_flat() && self.landscape.is_water(p) {
            return Some("open water: only the land along a road is zoned");
        }
        if self.under_facility(p) || self.ports.ports.values().any(|d| point_in_polygon(p, &d.corners())) {
            return Some("a station, yard or dock takes this ground");
        }
        if !self.landscape.is_flat() && !self.landscape.owns(p) && crate::landscape::tile_ring(crate::landscape::tile_of(p)) <= self.landscape.max_ring() {
            return Some("land the city has not bought: buy this tile first (Map, Buy land)");
        }
        let h = self.parcel_half();
        if p.x.abs() > h || p.y.abs() > h {
            return Some("past the edge of the buildable land");
        }
        let fronting = |s: &crate::roads::Segment| !s.is_rail() && !s.fronts_nothing();
        match self.roads.nearest_where(p, fronting) {
            Some((sid, _, q)) => {
                let d = q.distance(p) - self.roads.segment(sid).half_width();
                if d <= crate::zoning::SIDEWALK + 0.5 {
                    None
                } else if d <= crate::zoning::PARCEL_REACH {
                    // [r30-ringlots] (PT31-30) What the cutter left here and
                    // why, from the land itself: it was assumed a scrap,
                    // and said so over a wide band between two rings.
                    self.gap_why_at(p, cache)
                } else {
                    Some("too far from a street or path: land is zoned along roads")
                }
            }
            None => Some("no street or path here: draw a road to zone along it"),
        }
    }
}

impl World {
    /// [r30-ringlots] (PT31-30) Why the land at `p` (no parcel on it,
    /// within reach of a street) has no parcel: the gap it lies in
    /// (`zoning::parcel_gaps`, the land the cut would parcel less the
    /// parcels as cut and the lots), judged by its size and shape. None where `p` is
    /// in no gap: a road's or a junction's own ground, or a seam between
    /// parcels. The gaps of each 48 m cell and the water mask are kept
    /// with the parcels (`ParcelMap::gaps_cached`, dropped at every new
    /// cut), as the Zone tool asks every frame.
    fn gap_why_at(&self, p: Vec2, cache: &crate::zoning::GapCache) -> Option<&'static str> {
        const CELL: f32 = 48.0;
        // Round the cell: enough to judge a gap's size and shape (a scrap
        // is under 240 m2), small to keep a miss cheap.
        const PAD: f32 = 30.0;
        let cell = ((p.x / CELL).floor(), (p.y / CELL).floor());
        let lo = Vec2::new(cell.0, cell.1) * CELL - Vec2::splat(PAD);
        let hi = lo + Vec2::splat(CELL + PAD * 2.0);
        let near: Vec<usize> = self.parcels.in_box(lo, hi);
        let near_lots: Vec<&Vec<Vec2>> = self.lots.values().filter(|l| crate::geom::boxes_overlap(crate::geom::bounds(&l.polygon), (lo, hi), 1.0)).map(|l| &l.polygon).collect();
        // The city and its cut: a new cut, a road laid or a different
        // city empties the cache.
        let area: f64 = self.parcels.parcels.iter().map(|q| q.area as f64).sum();
        let stamp = [self.parcels.version, self.parcels.len() as u64, area.to_bits(), self.roads.segments.len() as u64, self.roads.nodes.len() as u64, self.parcel_cut.raw.len() as u64];
        // The cell, and the outlines of the parcels and lots near it.
        let outline = |o: &[Vec2]| crate::hash::fnv_words(o.iter().flat_map(|v| [v.x.to_bits() as u64, v.y.to_bits() as u64]));
        let key: Vec<u64> = [cell.0.to_bits() as u64, cell.1.to_bits() as u64, near.len() as u64, near_lots.len() as u64]
            .into_iter()
            .chain(near.iter().map(|&i| outline(&self.parcels.parcels[i].polygon)))
            .chain(near_lots.iter().map(|l| outline(l)))
            .collect();
        let gaps = cache.gaps(&stamp, key, || self.water_mask(), |water| {
            // As `cut_inputs`, with the water mask kept in the cache.
            let h = self.parcel_half();
            let clip = Some((Vec2::splat(-h), Vec2::splat(h)));
            let shore = self.shore.reach_water.then_some(crate::zoning::SHORE_REACH);
            // The parcels as cut (`raw`: also those then left out under a
            // station footprint or on a tile not bought, which have their
            // own reasons), and the lots.
            let near_raw = self.parcel_cut.raw.iter().filter(|q| crate::geom::boxes_overlap(crate::geom::bounds(&q.polygon), (lo, hi), 1.0)).map(|q| q.polygon.as_slice());
            let covered: Vec<&[Vec2]> = near.iter().map(|&i| self.parcels.parcels[i].polygon.as_slice()).chain(near_raw).chain(near_lots.iter().map(|l| l.as_slice())).collect();
            crate::zoning::parcel_gaps(&self.roads, water, clip, shore, &covered, Some((lo, hi)))
        });
        let g = gaps.iter().find(|g| point_in_polygon(p, &g.outline))?;
        // [r26-backlots] Ground under a low road deck (or round its
        // columns) is left bare on purpose.
        if g.area >= crate::zoning::GAP_MIN_AREA && (self.deck_cap_of(&g.outline) == Some(0) || self.pillars_on(&g.outline)) {
            return Some("ground under a low road deck: left to the undercroft");
        }
        Some(g.why)
    }

    /// [r30-ringlots] (PT31-30) The Zone tool's reason at `p` with what
    /// lies behind it, for the inspector and the remote API: the player's
    /// words say what to do; this says why the land is bare.
    pub fn no_parcel_debug(&self, p: Vec2) -> Option<String> {
        let why = self.no_parcel_why(p)?;
        Some(if why == crate::zoning::GAP_RECUT {
            format!("{why} [open land within reach of a street that no parcel or lot covers, though a whole cut of these roads parcels it: a local recut (zoning/recut.rs) before r30 left it bare]")
        } else {
            why.to_string()
        })
    }
}

/// [stable-parcels] A lot kept through a rebuild: its outline, centre and
/// everything on it stay; its frontage is found again on the new roads
/// (their ids change) the way it was made (`placed`: a city building's
/// lot, `make_placed_lot`).
pub(in crate::world) fn refresh_lot_roads(lot: &mut Lot, roads: &RoadNetwork, placed: bool) {
    let fresh = lot_on_roads(lot, roads, placed);
    take_lot_roads(lot, fresh);
}

/// `refresh_lot_roads`'s first half: the lot laid out afresh on `roads`.
fn lot_on_roads(lot: &Lot, roads: &RoadNetwork, placed: bool) -> Option<Lot> {
    if placed {
        // [attractions] The city's own ground keeps its street front
        // whatever notches its plots left (a landmark over joined plots).
        crate::zoning::make_placed_lot(lot.zone, lot.polygon.clone(), lot.center, roads).filter(|f| !f.landlocked).or_else(|| crate::zoning::make_placed_lot_concave(lot.zone, lot.polygon.clone(), lot.center, roads))
    } else {
        crate::zoning::make_lot_again(lot, roads)
    }
}

/// `refresh_lot_roads`'s second half: what of `fresh` hangs off the roads.
fn take_lot_roads(lot: &mut Lot, fresh: Option<Lot>) {
    let Some(f) = fresh else { return };
    lot.corners = f.corners;
    lot.front_edge = f.front_edge;
    lot.front_dir = f.front_dir;
    lot.front_segment = f.front_segment;
    lot.front_t = f.front_t;
    lot.access_node = f.access_node;
    lot.car_segment = f.car_segment;
    lot.car_point = f.car_point;
    lot.landlocked = f.landlocked;
}

/// [r4-leisure] A commercial stroke's sub-zone: leisure paints leisure land
/// (`LandUse::Entertainment`, its sub-zone the land use itself); leisure
/// land painted with another sub-zone is plain commercial with it.
fn commercial_paint(land_use: Option<LandUse>, sub: Option<&str>) -> (Option<LandUse>, Option<&str>) {
    use crate::commercial::CommercialSub;
    match (land_use, sub.map(|k| (k, CommercialSub::from_key(k)))) {
        (Some(LandUse::Commercial), Some((_, Some(CommercialSub::Leisure)))) => (Some(LandUse::Entertainment), None),
        (Some(LandUse::Entertainment), Some((k, s))) if s != Some(CommercialSub::Leisure) && CommercialSub::is_choice(k) => (Some(LandUse::Commercial), Some(k)),
        (Some(LandUse::Entertainment), _) => (Some(LandUse::Entertainment), None),
        _ => (land_use, sub),
    }
}

#[cfg(test)]
#[path = "ring_parcel_tests.rs"]
mod ring_parcel_tests;
