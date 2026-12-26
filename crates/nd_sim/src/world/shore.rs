//! [waterfront] The world side of the shore (`crate::shore`): marking the
//! lots that meet the water, the public beaches (access, weather, crowds,
//! contamination, what they do for the land and the people round them),
//! the private jetties of businesses on the water and the loads their
//! coasters bring in.
//!
//! Hooks elsewhere (one line each): `plan.rs` cuts parcels to the water
//! (`cut_parcels`), marks lots after a rebuild (`mark_shore_lots`) and lets
//! the Zone tool paint beaches (`paint_parcels_with`); `park.rs` lays a
//! beach out as sand (`plan_parks`); `mod.rs` runs [`World::hourly_shore`]
//! at :33 and [`World::daily_shore`] at midnight; `develop.rs` splats the
//! premiums into the land value; `market.rs` imports through a private
//! quay first; `places.rs` keeps people off shut beaches and draws them to
//! open ones in the heat; `tourism.rs` lists beaches as sights; `crate::walk`
//! lets a beach gate only into a park.
//!
//! Deterministic: no draw from the world's RNG; ties go to the lower id.

use super::*;
use crate::shore::{self, BeachState, Jetty, JettyKind};

/// How far a tourist's visit to a beach may land from its boardwalk.
const BEACH_SPOT_REACH: f32 = 400.0;

/// How deep a step down to a beach is, meters.
const BEACH_TREAD: f32 = 0.3;

impl World {
    // ── lots on the water ──────────────────────────────────────────────

    /// [r19-fix3] The top of the sidewalk at `p` when `p` is on a street's
    /// corridor at grade, else `None`.
    pub fn promenade_top(&self, p: Vec2) -> Option<f32> {
        let r = Vec2::splat(30.0);
        self.roads
            .segments_in_box(p - r, p + r)
            .filter_map(|sid| {
                let s = self.roads.segment(sid);
                if !s.alive || !s.is_street() || s.bridge || s.tunnel || s.viaduct {
                    return None;
                }
                let (a, b) = self.roads.segment_points(sid);
                let (t, q) = crate::roads::project_on_segment(p, a, b);
                let d = q.distance(p);
                (d <= s.corridor_half_width() + 0.6).then(|| (d, self.road_height(sid, t) + crate::walk::SIDEWALK_TOP))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, z)| z)
    }

    /// [r45-crowd] The steps at the door of the beach lot `id`, from the
    /// sidewalk down the promenade's wall to the sand. None: the sand lies
    /// at the sidewalk's height there, or no street passes the door. The
    /// wall and the steps are drawn from them (`nd_procgen::lot_ground`), and
    /// whoever comes and goes walks on them (`WalkGraph::steps`). (Only the
    /// drawing knew of its steps, one flight every 24 m of wall: people
    /// walked along the sand under them, up to the chest in concrete, and
    /// sat on towels in the others.)
    pub fn beach_steps(&self, id: LotId) -> Option<crate::walk::Flight> {
        let lot = self.lots.get(id).filter(|l| self.relief && l.shore.beach && l.polygon.len() >= 3)?;
        let (door, inward, room) = shore::beach_door(lot);
        let sand = self.ground.steps.get(&id).map_or(self.lot_pad(id), |s| s.pad_at(door + inward * 0.3, self.lot_pad(id)));
        let top = self.promenade_top(door - inward * 0.3)?;
        let flight = crate::walk::Flight { a: door, za: top, b: door + inward, zb: sand };
        let run = (flight.steps().0 as f32 * BEACH_TREAD).min(room - 0.5);
        (top > sand + shore::PROMENADE_FROM && run > 0.5).then_some(crate::walk::Flight { b: door + inward * run, ..flight })
    }

    /// Which parcels the plan paints as beach: the newest stroke over a
    /// parcel wins (a later zone or stroke of anything else clears it).
    pub(super) fn parcel_beaches(&self, plan: &Plan) -> Vec<bool> {
        let mut out = vec![false; self.parcels.len()];
        // [r19-beach] (BF1) Painted beach, whatever its frontage.
        let mut painted = vec![false; self.parcels.len()];
        for g in plan.gestures.values() {
            match g {
                Gesture::Zone { polygon, .. } => {
                    if polygon.len() >= 3 && !crate::geom::self_intersects(polygon) {
                        for i in self.parcels.in_polygon(polygon) {
                            out[i] = false;
                            painted[i] = false;
                        }
                    }
                }
                Gesture::ParcelZone { parcels, land_use, industry } => {
                    let beach = *land_use == Some(LandUse::Park) && industry.as_deref() == Some(shore::BEACH_SUBZONE);
                    for k in parcels {
                        if let Some(i) = self.parcels.find(k) {
                            out[i] = beach && self.parcels.parcels[i].water_frontage >= crate::zoning::LotShore::MIN_FRONTAGE;
                            painted[i] = beach;
                        }
                    }
                }
                Gesture::Road { .. } | Gesture::Roundabout { .. } => {}
            }
        }
        // [r19-beach] (BF1) A scrap of ground between two beaches (a corner
        // sliver the parcel cut left with little or no frontage) is sand
        // too: a private sliver splitting one beach in two made no sense.
        let bridged: Vec<usize> = (0..out.len()).filter(|&i| painted[i] && !out[i] && self.beach_bridges(i, &|j| out[j])).collect();
        for i in bridged {
            out[i] = true;
        }
        out
    }

    /// [r19-beach] (BF1) Does parcel `i` share a side (2 m or more) with at
    /// least two parcels that are beaches (`is_beach`)? Then it may be a
    /// beach though it hardly reaches the water itself.
    pub(super) fn beach_bridges(&self, i: usize, is_beach: &dyn Fn(usize) -> bool) -> bool {
        let Some(p) = self.parcels.parcels.get(i) else { return false };
        let (lo, hi) = crate::geom::bounds(&p.polygon);
        let reach = (hi - lo).length() * 0.5 + 4.0;
        let mut n = 0;
        for j in self.parcels.in_circle(p.center, reach) {
            if j != i && is_beach(j) && shore::touching(&p.polygon, &self.parcels.parcels[j].polygon) {
                n += 1;
                if n >= 2 {
                    return true;
                }
            }
        }
        false
    }

    /// Parcels the effective plan (with the active project) paints as beach,
    /// for the zoning layer and the hover.
    pub fn planned_beaches(&self) -> Vec<bool> {
        self.parcel_beaches(self.effective_plan())
    }

    /// Why a parcel cannot be a public beach, or None.
    pub fn beach_refusal(&self, i: usize) -> Option<&'static str> {
        self.beach_refusal_with(i, &mut None)
    }

    /// [r19-fix4] (NR4) [`World::beach_refusal`] for a batch of parcels (a
    /// brush step, a stroke, a polygon): the plan's beaches are worked out
    /// at most once for the batch, in `beaches` (pass `&mut None` at the
    /// start, and keep it while the plan is unchanged), not once per
    /// sliver parcel.
    pub fn beach_refusal_with(&self, i: usize, beaches: &mut Option<Vec<bool>>) -> Option<&'static str> {
        let p = self.parcels.parcels.get(i)?;
        if let Some(why) = self.parcel_refusal(i, Some(LandUse::Park)) {
            return Some(why);
        }
        if p.water_frontage < crate::zoning::LotShore::MIN_FRONTAGE {
            // [r19-beach] (BF1) Unless it lies between two beaches (the
            // plan is read only beside two parcels on the water).
            let wet = |j: usize| self.parcels.parcels[j].water_frontage > 0.0;
            if !self.beach_bridges(i, &wet) || !{
                let beaches = beaches.get_or_insert_with(|| self.planned_beaches());
                self.beach_bridges(i, &|j| beaches.get(j).copied().unwrap_or(false))
            } {
                return Some("a beach must run down to the water (or lie between two beaches)");
            }
        }
        None
    }

    /// Every lot's frontage on the water and which way it lies, and the
    /// beaches the master plan paints. After lots are rebuilt or loaded.
    pub(super) fn mark_shore_lots(&mut self) {
        let water = self.water_mask();
        let beaches = self.parcel_beaches(&self.master);
        let mut beach_lots: std::collections::HashSet<LotId> = Default::default();
        // [r19-beach] (BF1) Lots of slivers between beaches, short of frontage.
        let mut bridging: std::collections::HashSet<LotId> = Default::default();
        for (i, p) in self.parcels.parcels.iter().enumerate() {
            if beaches.get(i).copied().unwrap_or(false) {
                if let Some(l) = p.lot {
                    beach_lots.insert(l);
                    if p.water_frontage < crate::zoning::LotShore::MIN_FRONTAGE {
                        bridging.insert(l);
                    }
                }
            }
        }
        // [r30-water] Lots cut against the outlines from before r30 are
        // judged by them (an older city loads with its waterfront as it was).
        let lots = &self.lots;
        self.shore.stair_lots.retain(|id| lots.contains_key(*id));
        let stair = if self.shore.stair_lots.is_empty() || self.landscape.is_flat() { None } else { self.landscape.site_water_polygons_stair().map(crate::zoning::WaterMask::new) };
        for (id, l) in self.lots.iter_mut() {
            let water = match &stair {
                Some(old) if self.shore.stair_lots.contains(&id) => old,
                _ => &water,
            };
            let (frontage, seaward) = if water.is_empty() { (0.0, Vec2::ZERO) } else { water.shoreline(&l.polygon) };
            l.shore.frontage = frontage;
            l.shore.seaward = seaward;
            l.shore.beach = l.land_use == LandUse::Park && beach_lots.contains(&id) && (l.shore.is_waterfront() || bridging.contains(&id));
        }
        // [r19-nature] and the nature parks
        self.mark_nature_lots();
    }

    /// [waterfront] Cut parcels down to the water along roads near it (on
    /// for cities started since; a save from before can switch it on). The
    /// parcels are re-cut now; lots follow at the next implement, and a
    /// building whose parcel changes shape then is pulled down like any
    /// other the works reshape.
    pub fn set_waterfront_parcels(&mut self, on: bool) {
        if self.shore.reach_water != on {
            self.shore.reach_water = on;
            // [stable-parcels] A full cut, not a local one.
            self.parcel_cut = Default::default();
            self.recut_parcels();
        }
    }

    // ── beaches ────────────────────────────────────────────────────────

    /// The beach on a lot (its park building and state), if it is one.
    pub fn beach_on(&self, lot: LotId) -> Option<(BuildingId, &BeachState)> {
        let b = self.lots.get(lot).filter(|l| l.shore.beach)?.building?;
        // [beaches] (H2) A lot of a merged beach: that beach.
        let a = self.shore.beach_anchor(b)?;
        self.shore.beaches.get(&a).map(|s| (a, s))
    }

    /// [beaches] (H2) The lots of a beach (its anchor's state's, or the
    /// anchor's own lot for a state from before merging).
    pub(super) fn beach_lots(&self, b: BuildingId) -> Vec<LotId> {
        match self.shore.beaches.get(&b) {
            Some(s) if !s.lots.is_empty() => s.lots.iter().copied().filter(|l| self.lots.contains_key(*l)).collect(),
            _ => self.buildings.get(b).map(|x| x.lot).into_iter().collect(),
        }
    }

    /// Can people go to the park on this lot now? Always for an ordinary
    /// park; a beach must be open, reachable and not deserted by the weather.
    /// [r31-people] And within the park's opening hours (`park_hours`).
    /// [r45-crowd] Nor in the rain (`too_wet_out`).
    pub fn park_open_for_visits(&self, lot: LotId) -> bool {
        !self.lots.get(lot).is_some_and(|l| self.too_wet_out(l.shore.beach)) && self.park_open(lot)
    }

    /// [r45-crowd] The same but for the rain, which each takes in their own way
    /// (`sits_out`).
    pub(super) fn park_open(&self, lot: LotId) -> bool {
        match self.lots.get(lot) {
            // [r31-island] (PT31-8) Nor after dusk: the sand empties for the night.
            Some(l) if l.shore.beach => !shore::beach_dark(self.clock.minute_of_day() as f32 / 60.0) && self.beach_on(lot).is_some_and(|(_, s)| s.usable() && s.appeal > 0.08),
            Some(l) => l.building.is_none_or(|b| self.park_open_for_an_outing(b)),
            None => true,
        }
    }

    /// What draws people to the park on this lot beyond an ordinary park:
    /// a beach in good weather.
    pub fn beach_pull(&self, lot: LotId) -> f32 {
        self.beach_on(lot).map_or(0.0, |(_, s)| if s.usable() { s.appeal * 0.8 - if s.crowded() { 0.3 } else { 0.0 } } else { 0.0 })
    }

    /// How inviting a beach is now for the weather and the hour.
    pub fn beach_appeal_now(&self) -> f32 {
        let hour = self.clock.minute_of_day() as f32 / 60.0;
        shore::beach_weather(self.weather.temp_c, self.weather.cloud, self.weather.spell, hour)
    }

    /// How inviting a beach is on a typical afternoon this week (for the
    /// tourists deciding to come, and the pressures).
    pub fn beach_appeal_season(&self) -> f32 {
        shore::beach_weather(self.weather.temp_at(14.0), self.weather.cloud.min(0.5), crate::weather::Spell::Normal, 14.0)
    }

    /// Worst contamination over a beach: the sand, and the water just off it.
    fn beach_contamination(&self, lot: &Lot) -> f32 {
        let c = &self.contamination;
        let mut worst = c.over(lot.center, &lot.polygon);
        let sea = lot.shore.seaward;
        if sea != Vec2::ZERO {
            let edge = lot.polygon.iter().copied().max_by(|a, b| a.dot(sea).total_cmp(&b.dot(sea))).unwrap_or(lot.center);
            for k in [8.0f32, 25.0, 50.0] {
                worst = worst.max(c.at(edge + sea * k));
            }
        }
        worst
    }

    /// Re-read which beaches can be walked to, when the walk graph changed:
    /// from the beach's own nodes over the graph to a pavement or path
    /// node. A beach gates only into parks (`crate::walk`), so that is a
    /// street or path it fronts, or a park that is reached.
    fn refresh_beach_access(&mut self) {
        if self.shore.access_version == self.walk.version && self.shore.beaches.values().all(|b| b.capacity > 0) {
            return;
        }
        self.shore.access_version = self.walk.version;
        let mut by_lot: HashMap<LotId, Vec<u32>> = HashMap::new();
        let beach_lots: Vec<LotId> = self.shore.beaches.keys().flat_map(|b| self.beach_lots(*b)).collect();
        if beach_lots.is_empty() {
            return;
        }
        for (i, n) in self.walk.nodes.iter().enumerate() {
            if let Some(l) = n.lot {
                if beach_lots.contains(&l) {
                    by_lot.entry(l).or_default().push(i as u32);
                }
            }
        }
        let ids: Vec<BuildingId> = self.shore.beaches.keys().copied().collect();
        for b in ids {
            let lots = self.beach_lots(b);
            if lots.is_empty() {
                continue;
            }
            let starts: Vec<u32> = lots.iter().flat_map(|l| by_lot.get(l).cloned().unwrap_or_default()).collect();
            let reached = self.walk_reaches_street(&starts, 4000);
            let area: f32 = lots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
            let cap = (area / shore::M2_PER_BATHER) as u32;
            if let Some(s) = self.shore.beaches.get_mut(&b) {
                s.access = reached;
                s.capacity = cap.max(4);
            }
        }
    }

    /// Does a breadth-first walk from `starts` reach a node that belongs to
    /// no lot (a pavement, crossing or path), within `limit` nodes?
    fn walk_reaches_street(&self, starts: &[u32], limit: usize) -> bool {
        let g = &self.walk;
        let mut seen: std::collections::HashSet<u32> = starts.iter().copied().collect();
        let mut queue: std::collections::VecDeque<u32> = starts.iter().copied().collect();
        while let Some(n) = queue.pop_front() {
            if g.nodes[n as usize].lot.is_none() {
                return true;
            }
            if seen.len() > limit {
                break;
            }
            for e in &g.adj[n as usize] {
                if seen.insert(e.to) {
                    queue.push_back(e.to);
                }
            }
        }
        false
    }

    /// [QA3-7] The name of a beach (or beach site) on a lot of the same run
    /// as `lot` (`shore::abutting`), if one stands there.
    fn run_beach_name(&self, lot: LotId) -> Option<String> {
        let me = self.lots.get(lot)?;
        let c = me.center;
        self.lots
            .iter()
            .filter(|(id, l)| *id != lot && l.shore.beach && l.land_use == LandUse::Park && l.center.distance(c) < 400.0)
            .filter(|(_, l)| shore::abutting(&me.polygon, &l.polygon))
            .filter_map(|(_, l)| l.building.and_then(|b| self.buildings.get(b)).filter(|b| b.land_use == LandUse::Park))
            .map(|b| b.name.clone())
            .find(|n| shore::is_beach_name(n))
    }

    /// [r19-feat2] (QA3-7) One name for each run of bare beach lots about
    /// to go up, the runs joined through beach lots already built on: the
    /// name a built lot of the run already has, else the name of the run's
    /// first lot (by id, so the same on every machine).
    fn run_names_for(&self, bare: &[LotId]) -> HashMap<LotId, String> {
        let mut out = HashMap::new();
        if bare.is_empty() {
            return out;
        }
        let near = |l: &crate::zoning::Lot| bare.iter().any(|b| self.lots[*b].center.distance(l.center) < 1200.0);
        let mut lots: Vec<LotId> = self.lots.iter().filter(|(_, l)| l.shore.beach && l.land_use == LandUse::Park && near(l)).map(|(id, _)| id).collect();
        lots.sort();
        let groups = shore::groups_of(&lots, |a, b| self.lots[a].center.distance(self.lots[b].center) < 400.0 && shore::abutting(&self.lots[a].polygon, &self.lots[b].polygon));
        for g in groups {
            let named = g
                .iter()
                .filter_map(|l| self.lots[*l].building.and_then(|b| self.buildings.get(b)))
                .filter(|b| b.land_use == LandUse::Park && shore::is_beach_name(&b.name))
                .min_by_key(|b| b.built_tick)
                .map(|b| b.name.clone());
            let name = named.unwrap_or_else(|| {
                let first = g.iter().copied().filter(|l| bare.contains(l)).min().unwrap_or(g[0]);
                let c = self.lots[first].center;
                shore::beach_name((c.x.round() as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (c.y.round() as i64 as u64) ^ 0xBEAC_4000)
            });
            for l in g {
                if bare.contains(&l) {
                    out.insert(l, name.clone());
                }
            }
        }
        out
    }

    /// The beaches as they stand: one per park building on a beach lot
    /// (named when it first opens as one); gone ones dropped.
    fn refresh_beach_list(&mut self) {
        // A beach is never developed like a lot: the city builds it, on the
        // hour after it is painted. [r19-beach] (BF2, Harvey 2026-11-27:
        // "buildings we want also need to take time to build") Every beach
        // goes up as a building site: one on a street as a park's lead site
        // (a builder, its crew, deliveries: `build_on_named`), one behind
        // other ground as a park's share laid out by its own crew
        // (`step_park_followers`), keeping pace with the lead site of its
        // beach if it has one. Before, a beach on a street waited for the
        // develop round's draw and went up as a site while the one beside
        // it, behind the street, opened at once (Harvey, "some public
        // beaches are constructing and others just immediately show
        // umbrellas").
        let bare: Vec<LotId> = self
            .lots
            .iter()
            .filter(|(id, l)| l.shore.beach && l.land_use == LandUse::Park && self.lot_free_for(*id, SiteRule::ANY))
            .map(|(id, _)| id)
            .collect();
        let run_names = self.run_names_for(&bare);
        for lot in bare {
            let c = self.lots[lot].center;
            let seed = (c.x.round() as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (c.y.round() as i64 as u64) ^ 0xBEAC_4000;
            let tier = Tier::for_land_value(self.land_value.at(c));
            // [QA3-7] A lot of a run already started takes its beach's name
            // (the sites of one painted strip had a name each).
            // [r19-feat2] Named by the whole run at once (`run_names_for`):
            // lots taken one by one only saw neighbours already started, so
            // a strip met in the wrong order got a name per stretch.
            let name = run_names.get(&lot).cloned().or_else(|| self.run_beach_name(lot)).unwrap_or_else(|| shore::beach_name(seed));
            if self.site_clear(lot, SiteRule::STREET) && self.build_on_named(lot, None, Some(name.clone())).is_some() {
                continue;
            }
            let value = self.lot_value(lot);
            let mut b = Building::new(lot, LandUse::Park, 0, tier, seed, name, self.clock.tick, value);
            let mut site = Construction::new(self.park_build_days(lot, tier));
            site.follows_park = true;
            site.deliveries = Construction::DELIVERIES;
            b.construction = Some(site);
            b.recompute_capacity();
            let id = self.buildings.insert(b);
            self.lots[lot].building = Some(id);
            self.events.push(SimEvent::BuildingBuilt(id));
        }
        let now: Vec<(BuildingId, LotId)> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.land_use == LandUse::Park && b.operating())
            .filter(|(_, b)| self.lots.get(b.lot).is_some_and(|l| l.shore.beach))
            .map(|(id, b)| (id, b.lot))
            .collect();
        // [beaches] (H2) Beach lots side by side are one beach: one name
        // and one state, held by the anchor (the oldest beach of the group,
        // so a beach keeps its name as lots are added to it).
        let by_lot: HashMap<LotId, BuildingId> = now.iter().map(|(b, l)| (*l, *b)).collect();
        let lot_ids: Vec<LotId> = now.iter().map(|x| x.1).collect();
        let groups = shore::groups_of(&lot_ids, |a, b| shore::abutting(&self.lots[a].polygon, &self.lots[b].polygon));
        let mut anchors: Vec<(BuildingId, Vec<BuildingId>, Vec<LotId>)> = Vec::new();
        for lots in groups {
            let mut members: Vec<BuildingId> = lots.iter().map(|l| by_lot[l]).collect();
            members.sort();
            let anchor = members.iter().copied().filter(|b| self.shore.beaches.contains_key(b)).min_by_key(|b| (self.buildings[*b].built_tick, *b)).unwrap_or(members[0]);
            let others: Vec<BuildingId> = members.into_iter().filter(|b| *b != anchor).collect();
            anchors.push((anchor, others, lots));
        }
        let keep: std::collections::HashSet<BuildingId> = anchors.iter().map(|x| x.0).collect();
        self.shore.beaches.retain(|b, _| keep.contains(b));
        for (b, others, lots) in anchors {
            if !self.shore.beaches.contains_key(&b) {
                // [r19-qa2] The name the site was given stays (it was
                // renamed on opening: "Marigold Shore" opened as "Lantern
                // Beach"), and no two beaches share one ("Sunset Sands" twice).
                let seed = self.buildings[b].seed;
                let given = self.buildings[b].name.clone();
                let mut name = if shore::is_beach_name(&given) { given } else { shore::beach_name(seed) };
                for k in 1..32u64 {
                    if !self.shore.beaches.values().any(|s| s.name == name) {
                        break;
                    }
                    name = shore::beach_name(seed.wrapping_add(k));
                }
                self.buildings[b].name = name.clone();
                self.shore.beaches.insert(b, BeachState { name, open: true, ..Default::default() });
                self.shore.access_version = 0;
                self.events.push(SimEvent::BuildingChanged(b));
            }
            let area: f32 = lots.iter().map(|l| self.lots[*l].area()).sum();
            let s = self.shore.beaches.get_mut(&b).expect("inserted above");
            if s.members != others || s.lots != lots {
                s.members = others.clone();
                s.lots = lots;
                s.area = area;
                self.shore.access_version = 0;
                let name = s.name.clone();
                // One name over the whole beach.
                for m in &others {
                    if self.buildings[*m].name != name {
                        self.buildings[*m].name = name.clone();
                    }
                    self.events.push(SimEvent::BuildingChanged(*m));
                }
                self.events.push(SimEvent::BuildingChanged(b));
            }
        }
    }

    /// On the hour: the beach list, access, contamination (a fouled beach
    /// closes with a sign, and opens when it clears), the weather's appeal
    /// and the crowd; the private jetties and their loads.
    pub(super) fn hourly_shore(&mut self) {
        self.refresh_beach_list();
        if !self.shore.beaches.is_empty() {
            self.refresh_beach_access();
            self.beach_fires();
            self.beach_crowds();
        }
        self.build_jetties();
        self.land_jetty_loads();
    }

    /// [r31-island] (PT31-8) The waterfront trades' umbrellas (a beach bar's
    /// sand, a resort's beach, a hotel's terrace) come down after sunset
    /// and go up in the morning: their buildings are redrawn when that
    /// changes (`shore::umbrellas_down`). [r45-crowd] And in the rain.
    pub(super) fn furl_umbrellas(&mut self) {
        let furled = self.sand_packed() >= 2;
        if self.shore.umbrellas_furled == Some(furled) {
            return;
        }
        let first = self.shore.umbrellas_furled.is_none();
        self.shore.umbrellas_furled = Some(furled);
        if first {
            return;
        }
        // [r33-fixes] (r31 review (r)) Only the trades that put umbrellas
        // out (`shore::umbrella_trade`), not every waterfront business:
        // twice a day every shop, workshop and marina on the water was
        // redrawn in one frame.
        let ids: Vec<BuildingId> = self
            .buildings
            .iter()
            .filter(|(_, b)| b.business().is_some_and(|z| shore::umbrella_trade(z.kind)) && self.lots.get(b.lot).is_some_and(|l| l.shore.is_waterfront()))
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            self.events.push(SimEvent::BuildingChanged(id));
        }
    }

    /// [r31-island] (PT31-8) On a big beach that has a bonfire tonight
    /// (`shore::bonfire_tonight`) a group of grown-ups, the ones nearest the
    /// fire, stays around it when the sand empties at dusk (`pack_up`), until
    /// it is put out (`wild::evening_fire_lit`: never on a fire-ban day). No
    /// random draws: the fires are hashes of the beach and the day.
    pub(super) fn beach_fires(&mut self) {
        let hour = self.clock.minute_of_day() as f32 / 60.0;
        let dark = shore::beach_dark(hour);
        let day = self.clock.day();
        let fire_on = dark && crate::wild::evening_fire_lit(crate::wild::OpenFire::Bonfire, hour, self.wild.ban);
        let ids: Vec<BuildingId> = self.shore.beaches.keys().copied().collect();
        // Tonight's fires.
        for b in &ids {
            let fire = if fire_on {
                let seed = slotmap::Key::data(b).as_ffi();
                let area = self.shore.beaches[b].area;
                let usable = self.shore.beaches[b].usable();
                (usable && shore::bonfire_tonight(seed, day, area))
                    .then(|| {
                        let lot = self.buildings.get(*b).and_then(|x| self.lots.get(x.lot))?;
                        let spots = lot.park.as_ref().map(|p| p.benches.as_slice()).unwrap_or(&[]);
                        if spots.is_empty() {
                            return Some(lot.center);
                        }
                        let k = (crate::hash::hash01(seed, day, 0xF1E5) * spots.len() as f32) as usize;
                        Some(spots[k.min(spots.len() - 1)].0)
                    })
                    .flatten()
            } else {
                None
            };
            if let Some(s) = self.shore.beaches.get_mut(b) {
                if s.fire != fire {
                    s.fire = fire;
                    s.shown = 0;
                }
            }
        }
    }

    /// The crowd on every beach this hour: the residents within reach who
    /// would go in this weather at this hour (each to their nearest usable
    /// beach), the visitors from out of town, and whoever of the sim's own
    /// people is on the sand.
    fn beach_crowds(&mut self) {
        let appeal = self.beach_appeal_now();
        // (building, centre, lot, area)
        let mut list: Vec<(BuildingId, Vec2, LotId, f32)> = Vec::new();
        let ids: Vec<BuildingId> = self.shore.beaches.keys().copied().collect();
        let mut polys: HashMap<BuildingId, Vec<Vec<Vec2>>> = HashMap::new();
        for b in &ids {
            let lots: Vec<&Lot> = self.beach_lots(*b).into_iter().filter_map(|l| self.lots.get(l)).collect();
            let Some(first) = lots.first() else { continue };
            let lot_id = self.buildings[*b].lot;
            // [beaches] (H2) The whole sand of a merged beach: the worst
            // contamination anywhere on it, its area, its middle.
            let worst = lots.iter().map(|l| self.beach_contamination(l)).fold(0.0f32, f32::max);
            let area: f32 = lots.iter().map(|l| l.area()).sum();
            let centre = if lots.len() == 1 { first.center } else { lots.iter().map(|l| l.center * l.area()).sum::<Vec2>() / area.max(1.0) };
            polys.insert(*b, lots.iter().map(|l| l.polygon.clone()).collect());
            let s = self.shore.beaches.get_mut(b).expect("a listed beach");
            s.contamination = worst;
            if s.open && worst >= shore::BEACH_CLOSE_AT {
                s.open = false;
            } else if !s.open && worst < shore::BEACH_REOPEN_AT {
                s.open = true;
            }
            s.appeal = appeal;
            list.push((*b, centre, lot_id, area));
        }
        // Residents to a usable beach within reach: each picks one by its
        // sand and how near it is (a hash of who they are and the day, so
        // neighbours spread over the beaches along a shore).
        let usable: Vec<(BuildingId, Vec2, f32)> = list.iter().filter(|(b, ..)| self.shore.beaches[b].usable()).map(|(b, c, _, a)| (*b, *c, *a)).collect();
        let mut catchment: HashMap<BuildingId, u32> = HashMap::new();
        if !usable.is_empty() {
            let day = self.clock.day();
            for c in self.citizens.values() {
                let Some(home) = c.home.and_then(|h| self.building_lot(h)).map(|l| l.center) else { continue };
                let weights: Vec<(BuildingId, f32)> = usable.iter().map(|(b, p, a)| (*b, p.distance(home), *a)).filter(|(_, d, _)| *d <= shore::BEACH_CATCHMENT).map(|(b, d, a)| (b, a.sqrt() / (1.0 + d / 300.0))).collect();
                let total: f32 = weights.iter().map(|w| w.1).sum();
                if total <= 0.0 {
                    continue;
                }
                let mut r = crate::pedestrians::hash01(c.seed, day, 0xBEAC) * total;
                let mut pick = weights[weights.len() - 1].0;
                for (b, w) in &weights {
                    if r < *w {
                        pick = *b;
                        break;
                    }
                    r -= w;
                }
                *catchment.entry(pick).or_default() += 1;
            }
        }
        let in_town = self.tourism.tourists.len() as f32;
        let n_usable = usable.len().max(1) as f32;
        for (b, ..) in list {
            let s = self.shore.beaches.get_mut(&b).expect("a listed beach");
            s.catchment = catchment.get(&b).copied().unwrap_or(0);
            let locals = s.catchment as f32 * shore::PEAK_SHARE * appeal;
            let visitors = in_town * 0.2 * appeal / n_usable;
            // A crowd past the comfortable one thins as people give up.
            let raw = locals + visitors;
            let cap = s.capacity.max(4) as f32;
            s.draw = if !s.usable() {
                0.0
            } else if raw > cap {
                cap + (raw - cap) * 0.5
            } else {
                raw
            };
        }
        self.reckon_beach_crowds();
        for s in self.shore.beaches.values_mut().filter(|s| s.usable()) {
            s.visits_today += s.visitors;
        }
    }

    /// [r45-crowd] Who is on the sand of every beach now, of the crowd this
    /// hour draws: all of it on a dry day, fewer in the rain and for a while
    /// after it (`Rain::out_now`); so on the hour, and every few minutes
    /// while that changes (`world/time_to_go.rs`).
    pub(super) fn reckon_beach_crowds(&mut self) {
        // The sim's own people there now.
        let mut here: HashMap<BuildingId, u32> = HashMap::new();
        for c in self.citizens.values() {
            let at = match &c.activity {
                Activity::Sitting { park, .. } => Some(*park),
                Activity::Visiting(b) => Some(*b),
                _ => None,
            };
            if let Some(b) = at.and_then(|b| self.shore.beach_anchor(b)) {
                *here.entry(b).or_default() += 1;
            }
        }
        let tourists: Vec<Vec2> = self.tourism.tourists.values().filter(|t| t.is_visible()).map(|t| t.pos).collect();
        let out = self.weather.rain.out_now(self.clock.tick);
        let ids: Vec<BuildingId> = self.shore.beaches.keys().copied().collect();
        for b in ids {
            let sand: Vec<&Lot> = self.beach_lots(b).into_iter().filter_map(|l| self.lots.get(l)).collect();
            if sand.is_empty() {
                continue;
            }
            let area: f32 = sand.iter().map(|l| l.area()).sum();
            let tourists_here = tourists.iter().filter(|p| sand.iter().any(|l| point_in_polygon(**p, &l.polygon))).count() as u32;
            let s = self.shore.beaches.get_mut(&b).expect("a listed beach");
            s.people_here = here.get(&b).copied().unwrap_or(0) + tourists_here;
            s.note = if !s.access {
                Some("no access: connect a path or a road, or a park next to it".to_string())
            } else if !s.open {
                Some(format!("closed: the water is fouled by industry ({:.0}% contaminated)", s.contamination * 100.0))
            } else if s.appeal < 0.02 {
                Some(if self.weather.spell == crate::weather::Spell::Storm {
                    "empty: a storm".to_string()
                } else if self.weather.temp_c < 12.0 {
                    // [r19-qa2] People of the sim's own may still walk
                    // there ("empty" with 26 on the sand, 4 swimming at 2 °C).
                    if s.people_here > 0 { format!("too cold to swim ({:.0} °C)", self.weather.temp_c) } else { format!("empty: too cold ({:.0} °C)", self.weather.temp_c) }
                } else {
                    "empty at this hour".to_string()
                })
            } else {
                None
            };
            if !s.usable() {
                s.visitors = 0;
                s.swimmers = 0;
                continue;
            }
            let total = ((s.draw * out).round() as u32).max(s.people_here).min((area / 4.0) as u32);
            s.visitors = total;
            let warm = ((self.weather.temp_c - 18.0) / 14.0).clamp(0.0, 1.0);
            // [r19-qa2] Nobody swims when the beach has no appeal (cold, storm, night).
            s.swimmers = if s.appeal < 0.02 { 0 } else { (total as f32 * (0.15 + 0.35 * warm)).round() as u32 };
            s.peak_today = s.peak_today.max(total);
        }
        // Redraw a beach whose crowd, sign or lights changed.
        // [r31-island] (PT31-8) Umbrellas down from half an hour after sunset.
        let night = shore::umbrellas_down(self.clock.minute_of_day() as f32 / 60.0);
        let packed = u32::from(self.sand_packed());
        let wet = u32::from(self.weather.rain.cue.is_some());
        let mut changed = Vec::new();
        for (b, s) in self.shore.beaches.iter_mut() {
            let key = (s.visitors / 4).min(60) | ((s.swimmers / 4).min(60) << 8) | (u32::from(!s.open) << 16) | (u32::from(night) << 17) | (u32::from(s.fire.is_some()) << 18) | (1 << 20) | (packed << 21) | (wet << 24);
            if key != s.shown {
                s.shown = key;
                changed.push(*b);
            }
        }
        for b in changed {
            // Every lot of a merged beach is redrawn with it.
            let members = self.shore.beaches.get(&b).map(|s| s.members.clone()).unwrap_or_default();
            self.events.push(SimEvent::BuildingChanged(b));
            for m in members {
                self.events.push(SimEvent::BuildingChanged(m));
            }
        }
    }

    /// Midnight: the day's beach tallies roll, and households near an
    /// open beach that people used today are a little happier.
    pub(super) fn daily_shore(&mut self) {
        let mut good: Vec<Vec2> = Vec::new();
        let lots: HashMap<BuildingId, Vec<LotId>> = self.shore.beaches.keys().map(|b| (*b, self.beach_lots(*b))).collect();
        for (b, s) in self.shore.beaches.iter_mut() {
            if s.usable() && s.visits_today > 0 {
                good.extend(lots[b].iter().filter_map(|l| self.lots.get(*l)).map(|l| l.center));
            }
            s.visits_yesterday = s.visits_today;
            s.visits_today = 0;
            s.peak_today = 0;
        }
        if good.is_empty() {
            return;
        }
        let homes: Vec<(CitizenId, Vec2)> = self.citizens.iter().filter_map(|(id, c)| c.home.and_then(|h| self.building_lot(h)).map(|l| (id, l.center))).collect();
        for (id, at) in homes {
            if good.iter().any(|p| p.distance(at) <= shore::BEACH_HAPPY_REACH) {
                let c = &mut self.citizens[id];
                c.mood = (c.mood + 0.02).min(1.0);
            }
        }
    }

    /// A spot on a beach for a visitor (a towel spot by their seed), for a
    /// sight at `at` on a beach's boardwalk; `at` itself otherwise.
    pub(super) fn beach_spot(&self, at: Vec2, seed: u64) -> Vec2 {
        let lot = self.shore.beaches.keys().flat_map(|b| self.beach_lots(*b)).filter_map(|l| self.lots.get(l)).filter(|l| l.center.distance(at) < BEACH_SPOT_REACH).min_by(|a, b| a.center.distance(at).total_cmp(&b.center.distance(at)));
        let left = self.towels_left();
        let spots: Vec<Vec2> = lot.and_then(|l| l.park.as_ref()).into_iter().flat_map(|p| &p.benches).map(|b| b.0).filter(|p| left.as_ref().is_none_or(|l| l.contains(&super::benches::seat_key(*p)))).collect();
        if spots.is_empty() { at } else { spots[(seed % spots.len() as u64) as usize] }
    }

    /// What open beaches and waterfront lots do for the land: a beach lifts
    /// the streets around it (less while it is shut), a lot on the water
    /// carries a premium by its frontage.
    pub(super) fn splat_shore(&self, b: &mut LandValueBuilder) {
        for l in self.lots.values() {
            if l.shore.is_waterfront() && !l.shore.beach {
                let (r, w) = shore::WATERFRONT_LIFT;
                b.splat(l.center, r, w * (l.shore.frontage / shore::FULL_FRONTAGE).min(1.0));
            }
        }
        for (bid, s) in &self.shore.beaches {
            let (r, w) = shore::BEACH_LIFT;
            let lift = if !s.access { w * 0.4 } else if s.open { w } else { w * 0.25 };
            // [beaches] Every lot of a merged beach lifts the land by it.
            for l in self.beach_lots(*bid).into_iter().filter_map(|l| self.lots.get(l)) {
                b.splat(l.center, r, lift);
            }
        }
    }

    // ── private jetties ────────────────────────────────────────────────

    /// The jetty a business on the water builds for itself, if any.
    pub fn jetty_kind_for(kind: BusinessKind) -> Option<JettyKind> {
        // [r16-tidy] A column of the catalogue now.
        crate::catalogue::business(kind).jetty
    }

    /// Businesses on the water that have none yet build their jetty (the
    /// works pay for theirs; a restaurant's pier and a rental's pontoon
    /// come with the building). Jetties of businesses gone or changed go.
    fn build_jetties(&mut self) {
        let tick = self.clock.tick;
        let stale: Vec<BuildingId> = self
            .shore
            .jetties
            .iter()
            .filter(|(b, j)| self.buildings.get(**b).and_then(|x| x.business()).and_then(|z| Self::jetty_kind_for(z.kind)) != Some(j.kind))
            .map(|(b, _)| *b)
            .collect();
        for b in stale {
            self.shore.jetties.remove(&b);
            self.events.push(SimEvent::BuildingChanged(b));
        }
        if self.landscape.is_flat() {
            return;
        }
        let candidates: Vec<(BuildingId, JettyKind)> = self
            .buildings
            .iter()
            .filter(|(id, b)| b.operating() && !self.shore.jetties.contains_key(id))
            .filter_map(|(id, b)| {
                let z = b.business().filter(|z| !z.closed)?;
                let k = Self::jetty_kind_for(z.kind)?;
                self.lots.get(b.lot).filter(|l| l.shore.is_waterfront())?;
                Some((id, k))
            })
            .collect();
        for (b, kind) in candidates {
            let paid = matches!(kind, JettyKind::Fishing | JettyKind::Cargo);
            if paid && self.buildings[b].business().is_none_or(|z| z.money < shore::JETTY_COST * 1.2) {
                continue;
            }
            let Some(lot) = self.lots.get(self.buildings[b].lot) else { continue };
            let Ok(mut j) = shore::plan_jetty(lot, &self.landscape, kind) else { continue };
            j.built = tick;
            if paid {
                if let Some(z) = self.buildings[b].business_mut() {
                    z.spend_today += shore::JETTY_COST;
                    // [ledger] Built by a contractor from out of town.
                    self.transfer(Account::Business(b), Account::Outside, shore::JETTY_COST, Kind::Building);
                }
            }
            self.shore.jetties.insert(b, j);
            self.events.push(SimEvent::BuildingChanged(b));
        }
    }

    /// The working cargo quay of a business, whose coasters can reach the
    /// world beyond the map.
    fn cargo_jetty(&self, b: BuildingId) -> Option<&Jetty> {
        self.shore.jetties.get(&b).filter(|j| j.kind == JettyKind::Cargo && self.buildings.get(b).is_some_and(|x| x.operating()))
    }

    /// Import through the buyer's own quay: the sea price, landed by a
    /// coaster a few hours on. False when it has none.
    pub(super) fn import_by_jetty(&mut self, to: BuildingId, cargo: Cargo) -> bool {
        if self.cargo_jetty(to).is_none() {
            return false;
        }
        let refund = cargo.price * (1.0 - crate::ports::SHIP_IMPORT_FACTOR);
        self.refund_import(to, refund);
        let due = self.clock.tick + shore::JETTY_LEAD_HOURS * 60;
        self.shore.inbound.push((to, Cargo { from: to, price: cargo.price * crate::ports::SHIP_IMPORT_FACTOR, ..cargo }, due));
        true
    }

    /// Loads due at a private quay are landed; a quay that went (its
    /// business closed or pulled down) sends them on by road.
    fn land_jetty_loads(&mut self) {
        if self.shore.inbound.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shore.inbound).into_iter().partition(|(_, _, t)| *t <= tick);
        self.shore.inbound = wait;
        for (b, cargo, _) in due {
            if self.cargo_jetty(b).is_some() {
                if let Some(j) = self.shore.jetties.get_mut(&b) {
                    j.loads += 1;
                    j.last_load = tick;
                }
                self.deliver(cargo);
            } else if self.buildings.contains_key(b) {
                self.dispatch_truck(super::market::TruckOrigin::CityEdge, cargo, 6);
            }
        }
    }
}

impl World {
    /// [waterfront] The middles of the public beaches people can use now.
    pub(super) fn usable_beach_centres(&self) -> Vec<Vec2> {
        self.shore
            .beaches
            .iter()
            .filter(|(_, s)| s.usable())
            .flat_map(|(b, _)| self.beach_lots(*b))
            .filter_map(|l| self.lots.get(l).map(|l| l.center))
            .collect()
    }
}
