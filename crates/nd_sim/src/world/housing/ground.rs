//! [r46-estates] Where an estate can go: plots side by side, with the
//! backland nobody zoned between them, that hold four to twelve of one
//! building. Empty plots first; a street where people live only when the
//! order says so, and by the rules every buyer keeps (`World::may`).

use super::*;
use crate::districts::Look;
use crate::housing::layout::{self, Piece};
use crate::housing::garden_ways;
use crate::landscape::{Footing, Garden, Grade, GradedPlot};

/// What may stand on the ground a developer takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HousingBar {
    /// Nothing: empty plots.
    #[default]
    Empty,
    /// Old houses the market may buy, where the new homes pay for the old.
    Old,
    /// Whatever the market put up (the developer tools).
    Any,
}

/// Days a house stands before anyone buys it for its plot.
const OLD_DAYS: u64 = 20;
/// Blocks of plots measured for one estate, the most promising first.
const TRIES: usize = 6;
/// The steepest its garden may fall, m per m: a planted bank between two
/// buildings or down to a street, and the garden's path and the way in
/// through the gate. Past that its rows would stand on terraces.
const BANK: f32 = 0.7;
const PATH: f32 = 0.22;

/// One plot of a site.
#[derive(Clone, Debug)]
pub struct SitePlot {
    /// Where the middle of its building stands, and the way it faces.
    pub at: Vec2,
    pub facing: Vec2,
    pub plot: Vec<Vec2>,
    /// In the front row, on the gate's street.
    pub front: bool,
    /// The lot it already is (houses keep the plots there are).
    pub lot: Option<LotId>,
}

/// A place for an estate, and the estate it would be.
#[derive(Clone, Debug)]
pub struct HousingSite {
    pub plan: BlockPlan,
    pub look: Look,
    pub custom: Custom,
    pub floors: u8,
    pub tier: Tier,
    /// The lots whose ground it takes.
    pub lots: Vec<LotId>,
    /// All of its ground, one outline.
    pub outline: Vec<Vec2>,
    pub plots: Vec<SitePlot>,
    pub walk: [Vec2; 2],
    pub gate: [Vec2; 2],
}

impl SitePlot {
    /// The way to its own street.
    fn outlook(&self) -> Vec2 {
        if self.front { self.facing } else { -self.facing }
    }
}

impl HousingSite {
    pub fn center(&self) -> Vec2 {
        self.plots.iter().map(|p| p.at).sum::<Vec2>() / self.plots.len().max(1) as f32
    }

    /// The design of its buildings, drawn from `seed`.
    pub fn design(&self, seed: u64, same: bool) -> Design {
        Design { seed, plan: self.plan, look: Some(self.look), tier: self.tier, floors: self.floors, half: self.plan.fit().half, same }
    }

    /// Homes in the buildings that go up first.
    pub fn first_phase_homes(&self) -> u32 {
        phases(self.plots.len()).iter().filter(|p| **p == 0).count() as u32 * self.design(0, true).homes() as u32
    }
}

/// Plots of one architecture lying together, and the unzoned backland in
/// between (indices into the parcels).
struct Quarter {
    look: Look,
    custom: Custom,
    lots: Vec<LotId>,
    scraps: Vec<usize>,
    area: f32,
}

/// Plots and ground, and what estates hold of them.
#[derive(Clone, Copy, Debug, Default)]
pub struct HousingTally {
    pub plots: f32,
    pub ground: f32,
    pub held_plots: f32,
    pub held_ground: f32,
}

impl HousingTally {
    /// The share estates hold, by plots or by ground, whichever is more.
    pub fn share(&self) -> f32 {
        (self.held_plots / self.plots.max(1.0)).max(self.held_ground / self.ground.max(1.0))
    }

    /// Would they stay within `share` with `n` more plots on `m2` more?
    fn has_room(&self, share: f32, n: usize, m2: f32) -> bool {
        self.held_plots + n as f32 <= share * self.plots && self.held_ground + m2 <= share * self.ground
    }
}

impl World {
    /// The plots of the city and of each district (0: outside the painted
    /// ones), and how many estates hold, finished or not.
    pub fn housing_tally(&self) -> (HousingTally, BTreeMap<u16, HousingTally>) {
        let mut city = HousingTally::default();
        let mut by: BTreeMap<u16, HousingTally> = BTreeMap::new();
        let id = |p: Vec2| self.districts.story_at(p).map_or(0, |d| d.id);
        for l in self.lots.values() {
            let m2 = l.area();
            let held = l.building.and_then(|b| self.buildings.get(b)).is_some_and(|b| b.plot.housing.is_some());
            for t in [&mut city, by.entry(id(l.center)).or_default()] {
                t.plots += 1.0;
                t.ground += m2;
                if held {
                    t.held_plots += 1.0;
                    t.held_ground += m2;
                }
            }
        }
        // One still buying its ground holds it already.
        for e in self.estate.housing.values().filter(|e| e.state == HousingState::Clearing) {
            let m2 = crate::geom::polygon_area(&e.site).abs();
            for t in [&mut city, by.entry(id(e.center())).or_default()] {
                t.held_plots += e.blocks.len() as f32;
                t.held_ground += m2;
            }
        }
        (city, by)
    }

    /// Could a developer have lot `lid` for an estate, and in which
    /// architecture? Else why not.
    fn housing_lot(&self, lid: LotId, bar: HousingBar) -> Result<(Look, Custom), String> {
        let l = self.lots.get(lid).ok_or("no such plot")?;
        if l.land_use != LandUse::Residential {
            return Err("not for homes".into());
        }
        if l.polygon.len() < 3 || l.shore.is_waterfront() || l.park.is_some() {
            return Err("a park or on the water".into());
        }
        let look = self.district_look_for(lid, LandUse::Residential).ok_or("a district with no architecture of its own")?;
        let custom = custom(Some(look)).ok_or("nobody builds estates in this architecture")?;
        if let Some(b) = l.building {
            if bar == HousingBar::Empty {
                return Err("built on".into());
            }
            self.housing_buyable(b, bar)?;
        }
        if self.estate.rezoned.contains_key(&lid) || self.estate.in_nimby(l.center) || self.under_a_deck(lid) || self.lot_on_track(lid) || !self.site_clear(lid, SiteRule::ANY_NOT_HISTORIC) {
            return Err("taken: rezoned, by a mansion, under a deck or promised".into());
        }
        Ok((look, custom))
    }

    /// May a developer buy `bid` to pull it down for an estate? Else why not.
    fn housing_buyable(&self, bid: BuildingId, bar: HousingBar) -> Result<(), String> {
        let b = self.buildings.get(bid).ok_or("gone")?;
        if b.plot.merged() {
            return Err("stands on joined plots".into());
        }
        match self.may(bid, MarketAction::Buy) {
            // The developer tools take a building site too.
            Err(super::super::may::MarketRefusal::NotOperating) if bar == HousingBar::Any && b.is_grown() && b.demolition.is_none() => return Ok(()),
            Err(no) => return Err(no.why()),
            Ok(()) if bar == HousingBar::Any => return Ok(()),
            Ok(()) => {}
        }
        if b.tier == Tier::High || b.plot.form.is_some() {
            return Err("too good to pull down".into());
        }
        if b.redev_offer.is_some() || b.notice_until.is_some() || self.in_densify_deal(bid) {
            return Err("sold to someone else".into());
        }
        if self.clock.tick.saturating_sub(b.built_tick) < OLD_DAYS * 1440 {
            return Err("nearly new".into());
        }
        Ok(())
    }

    /// The developer tools' answer to "why is there no estate here": of the
    /// plots within `r` of `at`, how many a developer could have and why not
    /// the rest; the groups they lie in, with the plots and ground of each,
    /// how many ways each could be laid out for `plan`, and what is wrong
    /// with the others.
    pub fn housing_ground_report(&self, at: Vec2, r: f32, plan: BlockPlan, bar: HousingBar) -> (BTreeMap<String, usize>, Vec<(Vec2, usize, f32, usize, Vec<&'static str>)>) {
        let mut why: BTreeMap<String, usize> = BTreeMap::new();
        for (lid, _) in self.lots.iter().filter(|(_, l)| l.center.distance(at) <= r) {
            let word = match self.housing_lot(lid, bar) {
                Err(no) => no,
                Ok((_, c)) if plan.is_house() && c.plans.contains(&plan) => self.house_place(lid, plan).map_or_else(|no| format!("could be had, but {no}"), |_| "could be had, and holds the house".into()),
                Ok(_) => "could be had".into(),
            };
            *why.entry(word).or_default() += 1;
        }
        let order = HousingOrder { near: Some((at, r)), plan: Some(plan), bar, ..Default::default() };
        let of = |q: &Quarter| {
            let all = self.housing_sites(q, plan, &order, None);
            let ways = all.iter().filter(|s| s.is_ok()).count();
            (self.lots[q.lots[0]].center, q.lots.len(), q.area, ways, all.into_iter().filter_map(|s| s.err()).collect())
        };
        (why, self.housing_quarters(bar, order.near).iter().map(of).collect())
    }

    /// Why `order` finds no place, for the developer tools.
    pub(super) fn why_no_housing(&self, order: &HousingOrder) -> String {
        let mut why: BTreeMap<&str, usize> = BTreeMap::new();
        for q in self.housing_quarters(order.bar, order.near) {
            for plan in order.plan.map_or_else(|| q.custom.plans.to_vec(), |p| vec![p]) {
                for no in self.housing_sites(&q, plan, order, None).into_iter().filter_map(|s| s.err()) {
                    *why.entry(no).or_default() += 1;
                }
            }
        }
        let why: Vec<String> = why.into_iter().map(|(no, n)| format!("; {n} times {no}")).collect();
        format!("no plots side by side there that hold four of one building{}", why.concat())
    }

    /// The groups of plots a developer could take, each of one architecture.
    fn housing_quarters(&self, bar: HousingBar, near: Option<(Vec2, f32)>) -> Vec<Quarter> {
        let close = |p: Vec2| near.is_none_or(|(at, r)| p.distance(at) <= r + 200.0);
        let open: Vec<(LotId, Look, Custom)> = self.lots.iter().filter(|(_, l)| close(l.center)).filter_map(|(id, _)| self.housing_lot(id, bar).ok().map(|(look, c)| (id, look, c))).collect();
        if open.len() < MIN_BLOCKS {
            return Vec::new();
        }
        // Backland nobody zoned, with no way to it: only a neighbor can use
        // it, and an estate makes a garden of it.
        let scraps: Vec<usize> = (0..self.parcels.parcels.len())
            .filter(|&i| {
                let p = &self.parcels.parcels[i];
                close(p.center) && !p.path_frontage && !p.under_deck && p.water_frontage <= 0.0 && self.free_parcel(i)
            })
            .collect();
        let polys: Vec<&[Vec2]> = open.iter().map(|(l, ..)| self.lots[*l].polygon.as_slice()).chain(scraps.iter().map(|i| self.parcels.parcels[*i].polygon.as_slice())).collect();
        let look_of = |k: usize| open.get(k).map(|o| o.1);
        // Which lie together: a shared edge, not a corner.
        const CELL: f32 = 48.0;
        let mut cells: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        let mut group: Vec<usize> = (0..polys.len()).collect();
        fn root(g: &mut [usize], mut k: usize) -> usize {
            while g[k] != k {
                g[k] = g[g[k]];
                k = g[k];
            }
            k
        }
        // The architecture of a group: a scrap takes whichever it joins.
        let mut looks: Vec<Option<Look>> = (0..polys.len()).map(look_of).collect();
        for k in 0..polys.len() {
            let (lo, hi) = crate::geom::bounds(polys[k]);
            let mut met: Vec<usize> = Vec::new();
            for y in (lo.y / CELL).floor() as i32..=(hi.y / CELL).floor() as i32 {
                for x in (lo.x / CELL).floor() as i32..=(hi.x / CELL).floor() as i32 {
                    let c = cells.entry((x, y)).or_default();
                    met.extend(c.iter().copied());
                    c.push(k);
                }
            }
            met.sort_unstable();
            met.dedup();
            for j in met {
                let (a, b) = (root(&mut group, k), root(&mut group, j));
                if a == b || (looks[a].is_some() && looks[b].is_some() && looks[a] != looks[b]) || crate::geom::shared_boundary(polys[k], polys[j]) < 2.0 {
                    continue;
                }
                let (top, low) = (a.min(b), a.max(b));
                looks[top] = looks[top].or(looks[low]);
                group[low] = top;
            }
        }
        let mut out: BTreeMap<usize, Quarter> = BTreeMap::new();
        for k in 0..polys.len() {
            let r = root(&mut group, k);
            let Some(look) = looks[r] else { continue };
            let Some(custom) = custom(Some(look)) else { continue };
            let q = out.entry(r).or_insert_with(|| Quarter { look, custom, lots: Vec::new(), scraps: Vec::new(), area: 0.0 });
            q.area += crate::geom::polygon_area(polys[k]).abs();
            if k < open.len() {
                q.lots.push(open[k].0);
            } else {
                q.scraps.push(scraps[k - open.len()]);
            }
        }
        out.into_values().filter(|q| !q.lots.is_empty()).collect()
    }

    /// Where lot `lid` lies, for a hash that outlives a renumbering.
    fn spot(&self, lid: LotId) -> u64 {
        self.lots.get(lid).map_or(0, |l| (l.center.x.to_bits() as u64) << 32 | l.center.y.to_bits() as u64)
    }

    /// The best place for an estate under `order`, or `None`. `room`: how
    /// much more ground estates may hold (`None`: whatever they like).
    pub fn housing_site(&self, order: &HousingOrder, room: Option<&(HousingTally, BTreeMap<u16, HousingTally>)>) -> Option<HousingSite> {
        let mut qs = self.housing_quarters(order.bar, order.near);
        let near = |q: &Quarter| order.near.map_or(0.0, |(at, _)| q.lots.iter().map(|l| self.lots[*l].center.distance(at)).fold(f32::MAX, f32::min));
        qs.retain(|q| {
            let need = q.custom.plans.iter().map(|p| plot_m2(*p)).fold(f32::MAX, f32::min) * MIN_BLOCKS as f32;
            q.area >= need * 0.8 && order.near.is_none_or(|(_, r)| near(q) <= r)
        });
        // The nearest where the order names a place, else the largest, with
        // some luck so a city's estates are not all on its biggest blocks.
        let luck = |q: &Quarter| 0.6 + 0.8 * hash01(order.seed, self.spot(q.lots[0]), 0x0E57);
        let mut ranked: Vec<(f32, Quarter)> = qs.into_iter().map(|q| (if order.near.is_some() { -near(&q) } else { q.area.min(12_000.0) * luck(&q) }, q)).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.lots[0].cmp(&b.1.lots[0])));
        let mut best: Option<(f32, HousingSite)> = None;
        for (_, q) in ranked.iter().take(TRIES) {
            let mut plans: Vec<BlockPlan> = order.plan.map_or_else(|| q.custom.plans.to_vec(), |p| vec![p]);
            // The likelier plan first, the other now and then.
            if plans.len() > 1 && hash01(order.seed, self.spot(q.lots[0]), 0x9A17) < 0.35 {
                plans.rotate_left(1);
            }
            for plan in plans {
                let Some(site) = self.housing_sites(q, plan, order, room).into_iter().find_map(|s| s.ok()) else { continue };
                let score = site.plots.len() as f32 - order.near.map_or(0.0, |(at, _)| site.center().distance(at) * 0.05);
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    best = Some((score, site));
                }
                break;
            }
            // Good enough: the first that holds one, where it has room to
            // choose, is what a developer would sign.
            if best.is_some() && order.near.is_none() {
                break;
            }
        }
        best.map(|b| b.1)
    }

    /// The estates of `plan` the plots of `q` would hold, the best first, and
    /// what is wrong with the other ways to lay them out.
    fn housing_sites(&self, q: &Quarter, plan: BlockPlan, order: &HousingOrder, room: Option<&(HousingTally, BTreeMap<u16, HousingTally>)>) -> Vec<Result<HousingSite, &'static str>> {
        // No more of them than the city and the district have room for.
        let district = self.lots.get(q.lots[0]).and_then(|l| self.districts.story_at(l.center)).map_or(0, |d| d.id);
        let fits = |n: usize, m2: f32| room.is_none_or(|(city, by)| city.has_room(CITY_SHARE, n, m2) && by.get(&district).is_some_and(|t| t.has_room(q.custom.share, n, m2)));
        const SHARE: &str = "the district or the city has its share of estates";
        const NOWHERE: &str = "the people there would have nowhere to go";
        let Some(mut most) = (MIN_BLOCKS..=order.most.unwrap_or(MAX_BLOCKS).clamp(MIN_BLOCKS, MAX_BLOCKS)).rev().find(|n| fits(*n, *n as f32 * plot_m2(plan))) else { return vec![Err(SHARE)] };
        let fine = |s: HousingSite| {
            if !fits(s.plots.len(), crate::geom::polygon_area(&s.outline).abs() * 0.95) {
                Err(SHARE)
            } else if order.bar != HousingBar::Any && !self.ground_pays(&s) {
                Err("the homes would not pay for what stands there")
            } else if order.bar != HousingBar::Any && !self.can_rehouse(self.living_on(&s)) {
                Err(NOWHERE)
            } else if order.near.is_some_and(|(at, r)| s.center().distance(at) > r + 60.0) {
                Err("too far off")
            } else if self.estate.housing.values().any(|e| e.design.plan == plan && layout::apart(&e.site, &s.outline) < SAME_DESIGN_M) {
                Err("too near another of the same design")
            } else if !plan.is_house() && !self.landscape.is_flat() && self.too_steep(&s) {
                Err("too steep for one garden")
            } else {
                Ok(s)
            }
        };
        loop {
            let sites = if plan.is_house() { self.house_rows(q, plan, most) } else { self.laid_blocks(q, plan, most) };
            if sites.is_empty() {
                return vec![Err("no room for four of them in rows")];
            }
            let sites: Vec<_> = sites.into_iter().map(|s| s.and_then(fine)).collect();
            // Fewer of them take less ground (on a deep block one row in place
            // of two) and put fewer people out.
            if most == MIN_BLOCKS || sites.iter().any(|s| s.is_ok()) || !sites.iter().any(|s| s.as_ref().is_err_and(|e| [SHARE, NOWHERE].contains(e))) {
                return sites;
            }
            most = (most / 2).max(MIN_BLOCKS);
        }
    }

    /// The buildings and ways of each estate that shares one ground, which
    /// is graded as one (`crate::landscape::Grade`); a suburb's houses keep
    /// their own plots.
    pub(in crate::world) fn housing_gardens(&self) -> Vec<Garden> {
        let mut by: BTreeMap<HousingId, Garden> = BTreeMap::new();
        for (bid, b) in self.buildings.iter().filter(|(_, b)| b.plot.housing.is_some()) {
            let Some((id, e, p)) = self.housing_of(bid).filter(|(_, e, _)| !e.design.plan.is_house()) else { continue };
            if let Some(block) = e.blocks.get((p.no as usize).wrapping_sub(1)) {
                let g = by.entry(id).or_insert_with(|| Garden { footings: Vec::new(), ways: garden_ways(e.walk, e.gate) });
                g.footings.push(Footing { lot: b.lot, at: block.at, facing: block.facing, half: e.design.half });
            }
        }
        by.into_values()
            .map(|mut g| {
                g.footings.sort_by_key(|f| f.lot);
                g
            })
            .collect()
    }

    fn too_steep(&self, s: &HousingSite) -> bool {
        let g = self.housing_grade(s);
        g.steepest() > BANK || g.steepest_along(s.walk).max(g.steepest_along(s.gate)) > PATH
    }

    /// The ground `s` would have.
    fn housing_grade(&self, s: &HousingSite) -> std::sync::Arc<Grade> {
        let half = s.plan.fit().half;
        let lots: Vec<(Lot, &SitePlot)> = s.plots.iter().filter_map(|p| Some((self.estate_lot(&p.plot, LandUse::Residential, p.outlook()).ok()?, p))).collect();
        let level = |l: &Lot| crate::landscape::lot_pad(&self.roads, &self.road_z, &self.road_inner, l, &self.landscape);
        let plots: Vec<GradedPlot> = lots.iter().map(|(l, p)| GradedPlot { outline: &l.polygon, footing: Footing { lot: LotId::default(), at: p.at, facing: p.facing, half }, level: level(l) }).collect();
        let streets: Vec<_> = plots.iter().flat_map(|p| crate::landscape::street_edges_with(&self.roads, &self.road_z, &self.road_inner, p.outline)).collect();
        Grade::of(&plots, &garden_ways(s.walk, s.gate), &streets, None)
    }

    /// PROBE (r46): what stands on every estate the plots under `bar` would
    /// hold, and what the estate is worth.
    pub fn r46_prices(&self, bar: HousingBar) -> String {
        let mut out = String::new();
        for q in self.housing_quarters(bar, None) {
            for plan in q.custom.plans {
                for s in self.laid_blocks(&q, *plan, MAX_BLOCKS).into_iter().flatten() {
                    let d = s.design(0, true);
                    let homes = d.homes() as f64 * s.plots.len() as f64;
                    let ground: f64 = s.lots.iter().map(|l| self.land_price(*l)).sum();
                    let old = self.plots_price(&s.lots) - ground;
                    let worth = homes * crate::world::estate::price::unit_worth(s.tier);
                    let b = |f: fn(&Building) -> f64| s.lots.iter().filter_map(|l| self.buildings.get(self.lots[*l].building?)).map(f).sum::<f64>();
                    out += &format!(
                        "{plan:?} {}x{} {:?} at ({:.0},{:.0}): {} plots, homes {homes} for {}, floors now {:.1}, jobs {}, households {}, old {:.2}M / new {:.2}M = {:.2}; ground {:.2}M, value {:.2}, steep {}\n",
                        s.plots.len(), s.floors, s.tier, s.center().x, s.center().y, s.lots.len(), b(|b| b.homes as f64), b(|b| b.floors as f64) / s.lots.len() as f64, b(|b| b.jobs as f64), self.living_on(&s), old / 1e6, worth / 1e6, old / worth, ground / 1e6, self.lot_value(s.lots[0]), !self.landscape.is_flat() && self.too_steep(&s),
                    );
                }
            }
        }
        out
    }

    /// PROBE (r46): every way to lay out an estate of `plan` anywhere, with
    /// what its ground would be graded from, as JSON lines.
    pub fn r46_sites(&self, plan: BlockPlan) -> String {
        let mut out = String::new();
        let v = |p: Vec2| format!("[{:.3},{:.3}]", p.x, p.y);
        let vs = |p: &[Vec2]| format!("[{}]", p.iter().map(|p| v(*p)).collect::<Vec<_>>().join(","));
        for q in self.housing_quarters(HousingBar::Any, None) {
            if !q.custom.plans.contains(&plan) {
                continue;
            }
            for s in self.laid_blocks(&q, plan, MAX_BLOCKS).into_iter().flatten() {
                let half = s.plan.fit().half;
                let mut plots = Vec::new();
                let mut streets = Vec::new();
                for p in &s.plots {
                    let Ok(l) = self.estate_lot(&p.plot, LandUse::Residential, p.outlook()) else { continue };
                    let z = crate::landscape::lot_pad(&self.roads, &self.road_z, &self.road_inner, &l, &self.landscape);
                    plots.push(format!("{{\"o\":{},\"at\":{},\"f\":{},\"h\":{},\"z\":{z:.3},\"front\":{}}}", vs(&l.polygon), v(p.at), v(p.facing), v(half), p.front));
                    for [(a, za), (b, zb)] in crate::landscape::street_edges_with(&self.roads, &self.road_z, &self.road_inner, &l.polygon) {
                        streets.push(format!("[{},{za:.3},{},{zb:.3}]", v(a), v(b)));
                    }
                }
                out += &format!("{{\"plan\":\"{plan:?}\",\"walk\":{},\"gate\":{},\"plots\":[{}],\"streets\":[{}]}}\n", vs(&s.walk), vs(&s.gate), plots.join(","), streets.join(","));
            }
        }
        out
    }

    /// Do the homes on `s` pay for what stands there today? Sold for what
    /// they are worth they pay for building them, and what is left buys the
    /// old houses: empty land, or a street of few and cheap homes. Nothing
    /// need be over; that is the developer's risk. (The ground itself is paid
    /// for by whoever buys a home on it.)
    fn ground_pays(&self, s: &HousingSite) -> bool {
        let homes = s.design(0, true).homes() as f64 * s.plots.len() as f64;
        let ground: f64 = s.lots.iter().map(|l| self.land_price(*l)).sum();
        self.plots_price(&s.lots) - ground <= homes * crate::world::estate::price::unit_worth(s.tier) * (1.0 - super::money::BUILD_SHARE)
    }

    /// What `plan` would be on `lots`: its floors and its tier; `None` where
    /// a height limit leaves no room for one.
    fn housing_height(&self, plan: BlockPlan, look: Look, lots: &[LotId]) -> Option<(u8, Tier)> {
        let first = *lots.first()?;
        let n = lots.len() as f32;
        let value = lots.iter().map(|l| self.lot_value(*l)).sum::<f32>() / n;
        let at = lots.iter().filter_map(|l| self.lots.get(*l)).map(|l| l.center).sum::<Vec2>() / n;
        let busy = (self.land_density_at(at) / crate::podium::BUSY_DENSITY).clamp(0.0, 1.0);
        let town = if self.skyline.always { crate::towers::TOWER_MAX_M } else { crate::towers::height_for_population(self.citizens.len()) };
        let limit = lots.iter().filter_map(|l| self.height_limit_at(*l)).fold(town, f32::min);
        let cap = (limit / crate::towers::FLOOR_M[LandUse::Residential.index()]).floor().clamp(0.0, 255.0) as u8;
        let floors = plan.floors(0.5 * value + 0.5 * busy).min(cap);
        let tier = self.look_tier_on(look, LandUse::Residential, Tier::for_land_value(value), first);
        (floors >= plan.floors(0.0)).then_some((floors, tier))
    }

    /// The ways `q`'s ground could be laid out anew as an estate of `plan`,
    /// and what is wrong with those that will not do.
    fn laid_blocks(&self, q: &Quarter, plan: BlockPlan, most: usize) -> Vec<Result<HousingSite, &'static str>> {
        let polys: Vec<Vec<Vec2>> = q.lots.iter().map(|l| self.lots[*l].polygon.clone()).chain(q.scraps.iter().map(|i| self.parcels.parcels[*i].polygon.clone())).collect();
        let pieces: Vec<Piece> = polys.into_iter().enumerate().map(|(k, poly)| Piece { streets: if k < q.lots.len() { crate::zoning::street_edges(&poly, &self.roads) } else { Vec::new() }, poly }).collect();
        layout::lay_out(&pieces, &plan.fit(), MIN_BLOCKS, most)
            .into_iter()
            .map(|l| {
                let lots: Vec<LotId> = l.taken.iter().filter_map(|k| q.lots.get(*k).copied()).collect();
                let (floors, tier) = self.housing_height(plan, q.look, &lots).ok_or("nothing this tall may stand here")?;
                let plots: Vec<SitePlot> = l.blocks.iter().map(|b| SitePlot { at: b.at, facing: l.facing, plot: b.plot.clone(), front: !b.far, lot: None }).collect();
                // Everybody has a street at their door, and a van gets in.
                for p in &plots {
                    self.estate_lot(&p.plot, LandUse::Residential, p.outlook())?;
                }
                Ok(HousingSite { plan, look: q.look, custom: q.custom, floors, tier, lots, outline: l.outline, plots, walk: l.walk, gate: l.gate })
            })
            .collect()
    }

    /// Where a house of `plan` stands on plot `lid` and the way it faces:
    /// square to its street, in the middle of its front; else why it does not.
    fn house_place(&self, lid: LotId, plan: BlockPlan) -> Result<(Vec2, Vec2), &'static str> {
        let l = self.lots.get(lid).ok_or("no plot at all")?;
        self.estate_lot(&l.polygon, LandUse::Residential, l.front_dir)?;
        let (fit, facing) = (plan.fit(), l.front_dir);
        let half = fit.half + Vec2::splat(0.5);
        [fit.setback, fit.setback - 1.2, fit.setback - 2.4]
            .into_iter()
            .map(|s| l.entrance() - facing * (s + fit.half.y))
            .find(|at| layout::holds(&l.polygon, *at, facing, half))
            .map(|at| (at, facing))
            .ok_or("too narrow or too shallow for the house")
    }

    /// Runs of plots along one street in `q` that take a house each, as they
    /// are.
    fn house_rows(&self, q: &Quarter, plan: BlockPlan, most: usize) -> Vec<Result<HousingSite, &'static str>> {
        let can: BTreeMap<LotId, (Vec2, Vec2)> = q.lots.iter().filter_map(|l| self.house_place(*l, plan).ok().map(|p| (*l, p))).collect();
        // Next door: a long side in common, and the same street at the front.
        let next_door = |a: LotId, b: LotId| can[&a].1.dot(can[&b].1) > 0.8 && crate::geom::shared_boundary(&self.lots[a].polygon, &self.lots[b].polygon) > 8.0;
        let ids: Vec<LotId> = can.keys().copied().collect();
        let doors: BTreeMap<LotId, Vec<LotId>> = ids.iter().map(|a| (*a, ids.iter().copied().filter(|b| b != a && can[a].0.distance(can[b].0) < 70.0 && next_door(*a, *b)).collect())).collect();
        let mut seen: std::collections::BTreeSet<LotId> = Default::default();
        let mut rows: Vec<Vec<LotId>> = Vec::new();
        // From an end of each row along it.
        for ends in [true, false] {
            for &a in &ids {
                if seen.contains(&a) || (ends && doors[&a].len() != 1) {
                    continue;
                }
                let mut row = vec![a];
                seen.insert(a);
                while let Some(n) = doors[row.last().expect("not empty")].iter().copied().filter(|n| !seen.contains(n)).min_by(|x, y| can[x].0.distance(can[row.last().unwrap()].0).total_cmp(&can[y].0.distance(can[row.last().unwrap()].0)).then(x.cmp(y))) {
                    row.push(n);
                    seen.insert(n);
                }
                if row.len() >= MIN_BLOCKS {
                    row.truncate(most);
                    rows.push(row);
                }
            }
        }
        rows.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
        rows.into_iter()
            .take(3)
            .map(|row| {
                let (floors, tier) = self.housing_height(plan, q.look, &row).ok_or("nothing this tall may stand here")?;
                let polys: Vec<Vec<Vec2>> = row.iter().map(|l| self.lots[*l].polygon.clone()).collect();
                let outline = crate::zoning::joined_outline(&crate::zoning::weld(&polys, crate::zoning::WELD)).ok_or("its plots do not join up")?;
                let plots: Vec<SitePlot> = row.iter().map(|l| SitePlot { at: can[l].0, facing: can[l].1, plot: self.lots[*l].polygon.clone(), front: true, lot: Some(*l) }).collect();
                // The name stands at the first house's front corner.
                let l = &self.lots[row[0]];
                let away = (l.entrance() - plots[1].at).normalize_or_zero();
                let corner = if (l.front_edge[0] - l.front_edge[1]).dot(away) > 0.0 { l.front_edge[0] } else { l.front_edge[1] };
                let walk = [plots[0].at, plots[plots.len() - 1].at];
                Ok(HousingSite { plan, look: q.look, custom: q.custom, floors, tier, lots: row, outline, plots, walk, gate: [corner, corner - l.front_dir * 3.0] })
            })
            .collect()
    }
}

/// The ground one building of `plan` takes, about, m2.
fn plot_m2(plan: BlockPlan) -> f32 {
    let f = plan.fit();
    (f.half.x * 2.0 + f.gap.0 + (f.gap.1 - f.gap.0) * 0.35) * (f.depth() + 2.0)
}
