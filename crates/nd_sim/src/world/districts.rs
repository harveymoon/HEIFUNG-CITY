//! [districts] The world side of districts (`crate::districts`): painting,
//! policies, what they change about growth, the daily facelift of what
//! already stands, and per-district statistics.
//!
//! What a policy does:
//! - **New buildings** in the district take its [`Look`] (saved on the
//!   building), which sets their architecture (in `nd_procgen`), tier and
//!   height (`Look::tier`, `Look::floors`) and the trades favoured among
//!   the ones the market can carry (`Look::favours`).
//! - **Standing buildings** are refitted to the district's look a few at a
//!   time (a quarter a day): a district changes its face over days, not in
//!   one frame, the way Cities: Skylines replaces buildings after a
//!   specialisation is set. Historic districts keep their look (an
//!   industrial sub-zone still retools its businesses there: the check for
//!   Historic comes after the industry branch in `daily_districts`).
//! - **Historic** freezes the tier: no upgrades, no decay of tier, no
//!   redevelopment (`district_frozen`, read by the daily update).
//! - **Industry** policy is an industry bias that follows the district's
//!   cells (`World::industry_bias_at`); standing industry retools a quarter
//!   a day.
//! - Eco, historic and tech campus buildings lift the land value around
//!   them (`Look::land_value`).

use super::*;
use crate::districts::{CommercialSpec, District, Look, ResidentialSpec, MAX_DISTRICTS};
use crate::industry::IndustryKind;
use crate::story_defs::IndustryPolicy;
use crate::land_value::LandValueBuilder;

/// Share of the buildings out of step with their district refitted a day.
const FACELIFT_SHARE: f64 = 0.25;

/// [r25-stories] The city story's landmark: a site this far from the middle
/// of the town (the Promenade's: from the water) counts as half its size.
pub const LANDMARK_FALLOFF_M: f32 = 300.0;

/// [r25-stories] The daily chance that the owner of a works still trading
/// where its trade may not stand ([r25-empireind] a heavy works in the
/// Empire District, `World::works_barred`) closes it and rebuilds
/// it as shops: about one works in 80 a day, so an old Foundry Row's works
/// turn over across a season, not in a night.
pub const WORKS_CONVERT_OPEN_CHANCE: f64 = 1.0 / 80.0;
/// [r25-stories] ... and of one standing shut or empty.
pub const WORKS_CONVERT_SHUT_CHANCE: f64 = 0.25;
/// [r25-stories] At most this many such conversions begin a day.
pub const WORKS_CONVERT_PER_DAY: usize = 2;

/// What changes about one district's policy; `None` fields stay as they are.
#[derive(Clone, Debug, Default)]
pub struct PolicyChange {
    pub residential: Option<Option<ResidentialSpec>>,
    pub commercial: Option<Option<CommercialSpec>>,
    pub industry: Option<Option<IndustryKind>>,
    pub historic: Option<bool>,
    pub name: Option<String>,
    /// [supertall] The district's height limit (m), `Some(None)` to lift it.
    pub height_limit: Option<Option<f32>>,
    /// [stories] Pick a story (`Some(None)`: no story): its architecture,
    /// height limit and policies replace the district's. Applied before
    /// the fields above, so a height limit or a dial given with it wins.
    pub story: Option<Option<crate::stories::Story>>,
    /// [stories] Fine-tune policy dials, clamped to their ranges.
    pub policies: Vec<(crate::stories::Policy, f32)>,
}

/// One district's figures, for the window and the API.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DistrictStats {
    pub id: u16,
    pub name: String,
    pub policy: String,
    pub area_m2: f32,
    pub centroid: [f32; 2],
    pub lots: u32,
    pub vacant_lots: u32,
    /// Buildings standing (not sites), by land use index.
    pub buildings: u32,
    pub by_land_use: [u32; 6],
    pub by_tier: [u32; 3],
    pub under_construction: u32,
    /// Buildings already in the district's look.
    pub in_look: u32,
    pub homes: u32,
    pub residents: u32,
    pub jobs: u32,
    pub workers: u32,
    pub businesses_open: u32,
    pub hotels: u32,
    pub beds: u32,
    pub tourists_staying: u32,
    pub land_value_avg: f32,
    pub rent_avg: f32,
    pub attraction: f32,
}

impl World {
    // ── editing ─────────────────────────────────────────────────────────────

    /// A new, empty district; the name is generated when not given.
    pub fn create_district(&mut self, name: Option<String>) -> Result<u16, String> {
        let (seed, tick) = (self.config.seed, self.clock.tick);
        self.districts.create(name, seed, tick).ok_or_else(|| format!("at most {MAX_DISTRICTS} districts"))
    }

    /// Paint district `id` (0 erases) with a brush. Returns cells changed.
    pub fn paint_district_circle(&mut self, center: Vec2, radius: f32, id: u16) -> Result<usize, String> {
        if id != 0 && self.districts.get(id).is_none() {
            return Err(format!("no district {id}"));
        }
        self.fit_district_grid();
        let land = &self.landscape;
        let grown = land.is_grown();
        Ok(self.districts.paint_circle_on(center, radius.clamp(4.0, 400.0), id, |p| !grown || land.owns(p)))
    }

    /// Paint district `id` (0 erases) over a polygon.
    pub fn paint_district_polygon(&mut self, polygon: &[Vec2], id: u16) -> Result<usize, String> {
        if id != 0 && self.districts.get(id).is_none() {
            return Err(format!("no district {id}"));
        }
        if polygon.len() < 3 {
            return Err("a district polygon needs at least three corners".into());
        }
        self.fit_district_grid();
        let land = &self.landscape;
        let grown = land.is_grown();
        Ok(self.districts.paint_polygon_on(polygon, id, |p| !grown || land.owns(p)))
    }

    /// [r24-tiles] Grow the district grid over the land bought (on load and
    /// when a tile is bought), so districts can be painted there. Every
    /// district cell keeps its place; the start map's grid is untouched
    /// while no land is bought. Whether it grew.
    pub fn fit_district_grid(&mut self) -> bool {
        if !self.landscape.is_grown() {
            return false;
        }
        let (lo, hi) = self.landscape.owned_bounds();
        self.districts.grow_to(lo, hi)
    }

    pub fn remove_district(&mut self, id: u16) -> bool {
        self.districts.remove(id)
    }

    /// [r25-dense] (Harvey's answer 7) Air rights in district `id`: a
    /// supertall there buys its neighbours' air rights before it rises.
    pub fn set_district_air_rights(&mut self, id: u16, on: bool) -> Result<(), String> {
        let d = self.districts.get_mut(id).ok_or_else(|| format!("no district {id}"))?;
        d.policies.air_rights = on;
        Ok(())
    }

    /// [r29-cycling] Montreal's rule for district `id` (0: the city story):
    /// no right turn on red for cyclists (`Policies::no_bike_turn_on_red`).
    pub fn set_district_no_bike_turn_on_red(&mut self, id: u16, on: bool) -> Result<(), String> {
        let d = self.districts.get_story_mut(id).ok_or_else(|| format!("no district {id}"))?;
        d.policies.no_bike_turn_on_red = on;
        Ok(())
    }

    /// [r34-trees] District `id`'s 'keep trees' dial (0..1; `None`: its
    /// story's or by land use, `World::keep_trees_share`; 0 is the city
    /// story). Its built lots are redrawn with the trees they keep.
    pub fn set_district_keep_trees(&mut self, id: u16, keep: Option<f32>) -> Result<(), String> {
        let d = self.districts.get_story_mut(id).ok_or_else(|| format!("no district {id}"))?;
        d.keep_trees = keep.map(|k| k.clamp(0.0, 1.0));
        let changed: Vec<crate::BuildingId> = self
            .lots
            .iter()
            .filter(|(lid, _)| self.district_of_lot(*lid).is_some_and(|d| d.id == id))
            .filter_map(|(_, l)| l.building)
            .collect();
        self.events.extend(changed.into_iter().map(SimEvent::BuildingChanged));
        Ok(())
    }

    /// [r25-stories] District `id`'s own mall bias (`None`: its story's).
    pub fn set_district_mall_bias(&mut self, id: u16, bias: Option<f32>) -> Result<(), String> {
        let d = self.districts.get_mut(id).ok_or_else(|| format!("no district {id}"))?;
        d.mall_bias = bias.filter(|b| b.is_finite()).map(|b| b.clamp(0.0, 3.0));
        self.districts.version += 1;
        Ok(())
    }

    /// [r25-dense] Do supertalls on `lot` need their neighbours' air rights?
    pub fn air_rights_at(&self, lot: LotId) -> bool {
        self.district_of_lot(lot).is_some_and(|d| d.policies.air_rights)
    }

    /// Change a district's name or policies. The standing buildings follow
    /// over the next days (`daily_districts`).
    pub fn set_district_policy(&mut self, id: u16, change: PolicyChange) -> Result<(), String> {
        let d = self.districts.get_mut(id).ok_or_else(|| format!("no district {id}"))?;
        if let Some(s) = change.story {
            d.apply_story(s);
        }
        // [stories] Building types set by hand (the API, an older caller):
        // the district is custom from then on, its policies kept.
        if change.residential.is_some() || change.commercial.is_some() || change.industry.is_some() || change.historic.is_some() {
            d.story = None;
        }
        for (p, v) in change.policies {
            d.policies.set(p, v);
        }
        if let Some(r) = change.residential {
            d.residential = r;
        }
        if let Some(c) = change.commercial {
            d.commercial = c;
        }
        if let Some(i) = change.industry {
            d.industry = i;
        }
        if let Some(h) = change.historic {
            d.historic = h;
        }
        if let Some(l) = change.height_limit {
            d.height_limit = l.filter(|m| m.is_finite()).map(|m| m.clamp(10.0, crate::towers::TOWER_MAX_M));
        }
        if let Some(n) = change.name.filter(|n| !n.trim().is_empty()) {
            d.name = n.trim().chars().take(40).collect();
        }
        self.districts.version += 1;
        Ok(())
    }

    // ── reading ─────────────────────────────────────────────────────────────

    /// The district a lot is in (by its centre).
    pub fn district_of_lot(&self, lot: LotId) -> Option<&District> {
        // [r25-stories] the city story's outside the painted districts
        self.lots.get(lot).and_then(|l| self.districts.story_at(l.center))
    }

    /// [r25-stories] Set the city story (`None`: the plain city): new
    /// building and rebuilds take it, standing buildings keep their look
    /// (no facelift outside districts).
    pub fn set_city_story(&mut self, story: Option<crate::stories::Story>) {
        self.districts.set_city_story(story);
    }

    /// [r25-stories] A story for a new city picked "at random": by a hash
    /// of `seed` (no world draws), over the stories that suit a whole city
    /// (`Story::random_pool`: no height limit, builds industry and malls),
    /// so a random start is never a city with no towers or no works.
    pub fn random_story(seed: u64) -> crate::stories::Story {
        let pool = crate::stories::Story::random_pool();
        pool[(crate::hash::mix(seed, 0xC17E_5707) % pool.len() as u64) as usize]
    }

    /// The look a new building of `lu` on `lot` takes.
    pub fn district_look_for(&self, lot: LotId, lu: LandUse) -> Option<Look> {
        self.district_of_lot(lot).and_then(|d| d.look_for(lu))
    }

    /// [r25-stories] The landmark style (the story table's name for it) a
    /// building is drawn in: its district's landmark, in a story whose
    /// skyline is a landmark.
    pub fn story_landmark_style(&self, id: BuildingId) -> Option<&'static str> {
        let b = self.buildings.get(id)?;
        let d = self.district_of_lot(b.lot)?;
        if d.landmark != Some(id) {
            return None;
        }
        match d.story?.def().skyline {
            crate::story_defs::Skyline::Landmark { style, .. } => Some(style),
            _ => None,
        }
    }

    /// [r25-stories] Each district whose story has a landmark (a height
    /// limit) keeps one: its biggest operating shop or hall (`landmark_fit`;
    /// by plot area, then the oldest id; the city story's weighed towards
    /// the middle of the town, the Promenade's towards the shore), chosen
    /// once and kept while it stands there and fits. No world draws; the building is redrawn when it
    /// becomes (or stops being) the landmark.
    pub(super) fn daily_landmarks(&mut self) {
        let wants: Vec<u16> = self.districts.all().filter(|d| d.story.is_some_and(|s| matches!(s.def().skyline, crate::story_defs::Skyline::Landmark { .. }))).map(|d| d.id).collect();
        // Districts that no longer want one drop theirs.
        let drop: Vec<(u16, BuildingId)> = self.districts.all().filter(|d| !wants.contains(&d.id)).filter_map(|d| d.landmark.map(|b| (d.id, b))).collect();
        for (did, b) in drop {
            if let Some(d) = self.districts.get_story_mut(did) {
                d.landmark = None;
            }
            self.events.push(SimEvent::BuildingChanged(b));
        }
        if wants.is_empty() {
            return;
        }
        let holds = |w: &World, id: BuildingId, did: u16| -> bool {
            w.buildings.get(id).is_some_and(|b| Self::landmark_fit(b) && w.lots.get(b.lot).and_then(|l| w.districts.story_at(l.center)).is_some_and(|d| d.id == did))
        };
        let mut need: Vec<u16> = Vec::new();
        for &did in &wants {
            let cur = self.districts.get_story(did).and_then(|d| d.landmark);
            if cur.is_none_or(|b| !holds(self, b, did)) {
                need.push(did);
            }
        }
        if need.is_empty() {
            return;
        }
        // [r25-stories] (second review) Where the city's landmark should
        // stand: near the middle of the town, the Promenade's on the shore.
        let centre = need.contains(&0).then(|| self.city_centre());
        let mut best: std::collections::HashMap<u16, (f32, BuildingId)> = std::collections::HashMap::new();
        for (id, b) in self.buildings.iter() {
            if !Self::landmark_fit(b) {
                continue;
            }
            let Some(l) = self.lots.get(b.lot) else { continue };
            let Some(d) = self.districts.story_at(l.center) else { continue };
            if !need.contains(&d.id) {
                continue;
            }
            let area: f32 = b.plot.lots(b.lot).iter().filter_map(|l| self.lots.get(*l)).map(|l| l.area()).sum();
            let off = if d.story == Some(crate::stories::Story::Promenade) {
                Some(self.landscape.water_distance(l.center).max(0.0))
            } else if d.id == 0 {
                centre.map(|c| c.distance(l.center))
            } else {
                None
            };
            let score = off.map_or(area, |m| area / (1.0 + m / LANDMARK_FALLOFF_M));
            let e = best.entry(d.id).or_insert((score, id));
            if score > e.0 || (score == e.0 && id < e.1) {
                *e = (score, id);
            }
        }
        for did in need {
            let old = self.districts.get_story(did).and_then(|d| d.landmark);
            let new = best.get(&did).map(|x| x.1);
            if let Some(d) = self.districts.get_story_mut(did) {
                d.landmark = new;
            }
            for b in [old, new].into_iter().flatten() {
                self.events.push(SimEvent::BuildingChanged(b));
            }
        }
    }

    /// [r25-stories] May this building be its story's landmark? An
    /// operating shop, hall or night out, not a tower, mall or other form
    /// of its own, not a tenant, nor a trade whose own look must win (a car
    /// dealer, a diner: `BusinessKind::wears_own_look`).
    pub(crate) fn landmark_fit(b: &Building) -> bool {
        b.operating() && b.is_grown() && b.plot.tower.is_none() && b.plot.form.is_none_or(|f| f == crate::estate::Form::Merged) && !b.is_special() && matches!(b.land_use, LandUse::Commercial | LandUse::Entertainment) && b.business().is_none_or(|z| !z.kind.wears_own_look())
    }

    /// [r25-empireind] The industry policy on `lot`: its story's (a painted
    /// district's, else the city story's), else all industry.
    pub fn industry_policy(&self, lot: LotId) -> IndustryPolicy {
        self.district_of_lot(lot).and_then(|d| d.story).map_or(IndustryPolicy::All, |s| s.def().factors.industry)
    }

    /// [r25-empireind] May a business of `kind` open on `lot` (or a works
    /// of that kind stand there)? Every path that opens, moves, grows,
    /// retools or rebuilds a business asks this: in the Empire District
    /// light industry yes, heavy industry no (`IndustryPolicy::light_trade`).
    pub fn trade_allowed(&self, lot: LotId, kind: BusinessKind) -> bool {
        self.industry_policy(lot).allows(kind)
    }

    /// [r25-empireind] May a works of `kind` open on `lot` here, the site
    /// as well as the trade? [`World::trade_allowed`], and where only light
    /// industry may go up (the Empire District) the fish trades only on a
    /// lot on the water (a fish market on the waterfront, never a fishery
    /// six blocks inland). Where all industry is allowed, the trade alone.
    pub fn trade_fits(&self, lot: LotId, kind: BusinessKind) -> bool {
        match self.industry_policy(lot) {
            IndustryPolicy::All => true,
            pol => pol.allows(kind) && (kind.industry() != Some(IndustryKind::Fishing) || self.lots.get(lot).is_some_and(|l| l.shore.frontage > 0.0)),
        }
    }

    /// [r25-stories] [r25-empireind] A works whose trade may not stand on
    /// its lot (a heavy works in the Empire District), or an empty works
    /// shell there (no business: nothing trades in it, and the land's light
    /// trades open on vacant lots): no deal grows, merges, sells or
    /// rebuilds it as a works (`World::may`, `expand_into_neighbours`,
    /// `grow_site_in_place` refuse it); it is turned into shops by its
    /// owner over time (`convert_empire_works`, a shut or empty one
    /// sooner), and any ordinary rebuild makes it commercial
    /// (`redevelop_with`). Light works there, trading or shut, are not
    /// barred: they stay and grow as anywhere, and a shut one waits for the
    /// market like any shut works. City structures (power, depots, docks)
    /// are never barred.
    pub fn works_barred(&self, bid: BuildingId) -> bool {
        self.buildings.get(bid).is_some_and(|b| {
            b.land_use == LandUse::Industrial
                && !b.is_city_structure()
                && match &b.business() {
                    Some(z) => !self.trade_allowed(b.lot, z.kind),
                    None => self.industry_policy(b.lot) != IndustryPolicy::All,
                }
        })
    }

    /// [r25-empireind] `kind` if it may open on `lot` ([`World::trade_fits`]),
    /// else the light trade the market wants there
    /// ([`World::light_trade_for`]). Draws only when it swaps (only where
    /// the story bars a trade), so every other city's stream is as before.
    pub(super) fn allowed_or_light(&mut self, lot: LotId, kind: Option<BusinessKind>, _jobs: u16) -> Option<BusinessKind> {
        match kind {
            Some(k) if !self.trade_fits(lot, k) => self.light_trade_for(lot),
            k => k,
        }
    }

    /// [r25-stories] Once a day: old heavy works where only light industry
    /// may go up (the Empire District) are turned into shops by their owners, a few at
    /// a time (shut or empty ones sooner: [`WORKS_CONVERT_SHUT_CHANCE`], a
    /// trading one [`WORKS_CONVERT_OPEN_CHANCE`]), at most
    /// [`WORKS_CONVERT_PER_DAY`]. By hash: no world draws for the choice.
    pub(super) fn convert_empire_works(&mut self) {
        let day = self.clock.day();
        let mut picks: Vec<(f64, BuildingId)> = self
            .buildings
            .iter()
            .filter(|(id, b)| self.works_barred(*id) && self.works_convertible(*id, b))
            .filter_map(|(id, b)| {
                let shut = b.business().is_none_or(|z| z.closed);
                let chance = if shut { WORKS_CONVERT_SHUT_CHANCE } else { WORKS_CONVERT_OPEN_CHANCE };
                let roll = crate::hash::hash01(b.seed, day, 0xE3B1_C0AF) as f64;
                (roll < chance).then_some((roll, id))
            })
            .collect();
        picks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, bid) in picks.into_iter().take(WORKS_CONVERT_PER_DAY) {
            self.convert_works(bid);
        }
    }

    /// [r25-stories] May this works be rebuilt as shops now? Built,
    /// standing, ordinary, nothing else under way on it.
    fn works_convertible(&self, bid: BuildingId, b: &Building) -> bool {
        b.operating() && b.is_grown() && !b.is_special() && b.construction.is_none() && b.demolition.is_none() && b.plot.tower.is_none() && b.plot.megablock.is_none() && b.plot.pending_lots.is_empty() && b.notice_until.is_none() && !self.estate.reserved.contains_key(&b.lot) && !self.estate.holdouts.contains_key(&bid)
    }

    /// [r25-stories] The owner of the works at `bid` (where no industry
    /// may go up) closes it and rebuilds it as shops: its business, if it
    /// can, moves to a works outside (`pack_business`), the works comes
    /// down and a commercial building of the land's tier goes up in it,
    /// opening as the shop the market wants (`redevelop_with`). The owner
    /// keeps the building: nothing is sold, so no money changes hands but
    /// the business's own move. True if it began.
    pub fn convert_works(&mut self, bid: BuildingId) -> bool {
        let Some(b) = self.buildings.get(bid) else { return false };
        if !self.works_barred(bid) || !self.works_convertible(bid, b) {
            return false;
        }
        let (lot, name, look) = (b.lot, b.name.clone(), b.look);
        let value = self.lot_value(lot);
        let mut tier = Tier::for_land_value(value);
        if let Some(l) = look {
            tier = self.look_tier_on(l, LandUse::Commercial, tier, lot);
        }
        let floors = self.pick_floors(lot, LandUse::Commercial, tier).clamp(1, self.height_cap(lot).max(1));
        self.pack_business(bid, "the works closing for shops");
        let memory = format!("{name} closed: the works is being rebuilt as shops. Heavy industry is gone from here.");
        self.redevelop_with(bid, tier, floors, value, memory, false);
        self.tag_demolition(bid, crate::buildings::DemolitionReason::Redevelopment);
        self.estate.stats.works_converted_total += 1;
        let (tick, pos) = (self.clock.tick, self.lots.get(lot).map_or(Vec2::ZERO, |l| l.center));
        self.skyline.push_news(tick, format!("{name} closes; the old works is being rebuilt as shops"), pos, Some(bid));
        true
    }

    /// Standing buildings on this lot keep their tier (Historic).
    /// [r25-stories] Only in a district the player painted: the city story
    /// spreads the Old Town's look and height limit, never its freeze (no
    /// tier upgrades, malls, corps or tower sites anywhere would cripple a
    /// whole city).
    pub fn district_frozen(&self, lot: LotId) -> bool {
        self.lots.get(lot).and_then(|l| self.districts.at(l.center)).is_some_and(|d| d.historic)
    }

    // ── growth hooks ────────────────────────────────────────────────────────

    /// The business a new building on `lot` should open as because of
    /// tourism or the district's policy, or `None` to choose as usual:
    /// - a hotel on commercial land while visitors are being turned away
    ///   for want of a bed (more readily in a tourist quarter);
    /// - otherwise a weighted pick of the viable kinds, the district's
    ///   favoured trades weighing more.
    pub(super) fn district_business(&mut self, lot: LotId, lu: LandUse, jobs: u16) -> Option<BusinessKind> {
        // [r4-leisure-places] Leisure land too: the story's nights out.
        if lu != LandUse::Commercial && lu != LandUse::Entertainment {
            return None;
        }
        let look = self.district_look_for(lot, lu);
        // [r4-harbour] Harbour Pastel is a tourist quarter too.
        let tourist_quarter = look.is_some_and(Look::tourist_quarter);
        let demand = self.tourism.hotel_demand;
        let hotels_building = self.buildings.values().filter(|b| b.construction.is_some() && b.business().is_some_and(|z| z.kind == BusinessKind::Hotel)).count();
        // One hotel at a time is enough to answer a queue; a tourist quarter
        // builds them twice as eagerly.
        let need = crate::tourism::HOTEL_DEMAND_TO_BUILD * if tourist_quarter { 0.5 } else { 1.0 };
        let hotel_cover_ok = self.economy.cover_of(BusinessKind::Hotel).is_none_or(|c| c >= 0.85);
        if lu == LandUse::Commercial && demand >= need && hotels_building < 1 + (demand / 25.0) as usize && hotel_cover_ok {
            return Some(BusinessKind::Hotel);
        }
        let look = look?;
        let favours = look.favours();
        if favours.is_empty() {
            return None;
        }
        let mut viable = self.business_kinds_viable(lu, Some(jobs))?;
        // [capsule] A high-tech-only look keeps to its trades when any is viable.
        if look.favours_only() && viable.iter().any(|k| favours.iter().any(|(f, _)| f == k)) {
            viable.retain(|k| favours.iter().any(|(f, _)| f == k));
        }
        if viable.is_empty() {
            return None;
        }
        let weights: Vec<f32> = viable.iter().map(|k| favours.iter().find(|(f, _)| f == k).map_or(1.0, |(_, w)| *w)).collect();
        let total: f32 = weights.iter().sum();
        let mut r = crate::rng_for(self.stream_seed(Stream::DistrictBusiness), self.clock.tick ^ key64(lot)).random_range(0.0..total);
        for (k, w) in viable.iter().zip(&weights) {
            if r < *w {
                return Some(*k);
            }
            r -= w;
        }
        viable.last().copied()
    }

    /// Eco, historic and campus buildings lift the land around them.
    pub(super) fn splat_districts(&self, b: &mut LandValueBuilder) {
        for bld in self.buildings.values().filter(|b| b.operating()) {
            let Some((r, w)) = bld.look.and_then(|l| l.land_value()) else { continue };
            if let Some(lot) = self.lots.get(bld.lot) {
                b.splat(lot.center, r, w);
            }
        }
    }

    // ── the daily facelift ─────────────────────────────────────────────────

    /// A quarter of the buildings out of step with their district's policy
    /// are refitted each day: homes and shops to its look, industry to its
    /// sub-zone. Deterministic: each building rolls on its own seed and the
    /// day.
    pub(super) fn daily_districts(&mut self) {
        self.daily_landmarks();
        if self.districts.list.is_empty() && self.buildings.values().all(|b| b.look.is_none()) {
            return;
        }
        let day = self.clock.day() as u64;
        let ids: Vec<BuildingId> = self.buildings.keys().collect();
        for id in ids {
            let b = &self.buildings[id];
            // [supertall] a league tower keeps its own architecture
            // [r46-estates] ... and an estate's block that of its estate.
            if !b.operating() || !b.is_grown() || b.plot.tower.is_some() || b.plot.megablock.is_some() || b.plot.housing.is_some() {
                continue;
            }
            let Some(lot) = self.lots.get(b.lot) else { continue };
            let district = self.districts.at(lot.center).cloned();
            // [r25-stories] Outside the painted districts under a city
            // story, standing buildings keep their look: the city story
            // reaches them when they are rebuilt (Harvey's answer a).
            if district.is_none() && self.districts.city.is_some() {
                continue;
            }
            let mut rng = crate::rng_for(b.seed ^ 0xFACE, day);
            if !rng.random_bool(FACELIFT_SHARE) {
                continue;
            }
            // Industry: retool to the district's sub-zone.
            if b.land_use == LandUse::Industrial {
                // [r4-brick] The works take the district's look (Brick &
                // Steel builds them in brick), then retool below.
                let want = district.as_ref().and_then(|d| d.look_for(LandUse::Industrial));
                // [r4-oldstone] Not in a historic district: its works keep
                // what stands, as its homes and shops do (new ones are
                // built in the Old Stone look). [r25-stories] Nor a heavy
                // works where only light industry may stand (the Empire
                // District): an old Foundry Row's foundry stands as built
                // until it is rebuilt as shops. [r25-empireind] Its light
                // works take the Empire look.
                let barred = self.works_barred(id);
                if b.look != want && !district.as_ref().is_some_and(|d| d.historic) && !barred {
                    self.buildings[id].look = want;
                    self.events.push(SimEvent::BuildingChanged(id));
                }
                let b = &self.buildings[id];
                let Some(kind) = district.as_ref().and_then(|d| d.industry) else { continue };
                // [r8] Not a trade the town opened by pressure (a scrap yard, a
                // freight forwarder...): those serve the town, not the policy.
                if b.business().is_none_or(|z| z.kind.industry() == Some(kind) || z.kind == BusinessKind::Parking || crate::pressure::PressureKind::of_business(z.kind).is_some()) {
                    continue;
                }
                let lot_id = b.lot;
                let Some(site) = self.industry_site(lot_id) else { continue };
                let Some(bk) = crate::industry::pick_business(&crate::industry::business_weights(kind, &site), rng.random::<f32>()) else { continue };
                // [r25-empireind] Never to a trade the story bars here.
                if !self.trade_allowed(lot_id, bk) {
                    continue;
                }
                // (Only operating buildings get here: the refit is the same.)
                self.retool_business(id, bk, kind.max_floors());
                continue;
            }
            // Historic districts keep what stands, whatever it looks like.
            if district.as_ref().is_some_and(|d| d.historic) {
                continue;
            }
            let want = district.as_ref().and_then(|d| d.look_for(b.land_use));
            if b.look == want {
                continue;
            }
            let value = self.lot_value(b.lot);
            let b = &mut self.buildings[id];
            b.look = want;
            // A refit keeps the tenants and the size; the tier follows the
            // look (the stacks come down a step, a campus goes up).
            if let Some(l) = want {
                let t = l.tier(b.tier);
                if t != b.tier {
                    b.tier = t;
                    b.recompute_capacity();
                    b.update_rent(value);
                }
            }
            self.events.push(SimEvent::BuildingChanged(id));
        }
    }

    // ── statistics ─────────────────────────────────────────────────────────

    /// Every district's figures, in id order.
    pub fn district_stats(&self) -> Vec<DistrictStats> {
        let ext = self.districts.grid.extents();
        let mut out: Vec<DistrictStats> = self
            .districts
            .list
            .iter()
            .map(|d| {
                let e = ext.get(&d.id);
                DistrictStats {
                    id: d.id,
                    name: d.name.clone(),
                    policy: d.policy_label(),
                    area_m2: e.map_or(0.0, |e| e.area_m2()),
                    centroid: e.map_or([0.0, 0.0], |e| e.centroid().to_array()),
                    ..Default::default()
                }
            })
            .collect();
        let index: HashMap<u16, usize> = out.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let mut lv_sum = vec![0.0f32; out.len()];
        let mut rent_n = vec![0u32; out.len()];
        let mut rent_sum = vec![0.0f32; out.len()];
        for (lot_id, lot) in self.lots.iter() {
            let id = self.districts.grid.at(lot.center);
            let Some(&i) = index.get(&id) else { continue };
            let s = &mut out[i];
            s.lots += 1;
            lv_sum[i] += self.land_value.at(lot.center);
            let Some(b) = lot.building.and_then(|b| self.buildings.get(b)) else {
                if lot.usable() {
                    s.vacant_lots += 1;
                }
                continue;
            };
            // [review] A merged building spans several lots: counted once,
            // at its own (it was counted once per plot, two to four times).
            if b.lot != lot_id {
                continue;
            }
            if b.construction.is_some() {
                s.under_construction += 1;
                continue;
            }
            s.buildings += 1;
            s.by_land_use[b.land_use.index()] += 1;
            s.by_tier[b.tier.index()] += 1;
            let want = self.districts.get(id).and_then(|d| d.look_for(b.land_use));
            if want.is_some() && b.look == want {
                s.in_look += 1;
            }
            s.homes += b.homes as u32;
            s.residents += b.residents.len() as u32;
            s.jobs += b.jobs as u32;
            s.workers += b.workers.len() as u32;
            if let Some(z) = b.business().filter(|z| !z.closed) {
                s.businesses_open += 1;
                if z.kind == BusinessKind::Hotel {
                    s.hotels += 1;
                    s.beds += self.hotel_beds(lot.building.expect("the lot's building")) as u32;
                }
            }
            if b.homes > 0 {
                rent_n[i] += 1;
                rent_sum[i] += b.rent;
            }
        }
        for t in self.tourism.tourists.values() {
            if let Some(&i) = self.building_lot(t.hotel).and_then(|l| index.get(&self.districts.grid.at(l.center))) {
                out[i].tourists_staying += 1;
            }
        }
        for a in &self.tourism.attractions {
            if let Some(&i) = index.get(&self.districts.grid.at(a.pos)) {
                out[i].attraction += a.score;
            }
        }
        for (i, s) in out.iter_mut().enumerate() {
            s.land_value_avg = if s.lots > 0 { lv_sum[i] / s.lots as f32 } else { 0.0 };
            s.rent_avg = if rent_n[i] > 0 { rent_sum[i] / rent_n[i] as f32 } else { 0.0 };
        }
        out
    }
}
