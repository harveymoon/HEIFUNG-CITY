//! [r34-wild] National Parks in the world (`crate::wild`): a park painted
//! with the Zone tool's National Park sub-zone. It is a nature park (the
//! ground left as it lies, trails, `crate::nature_park`) and protected land:
//! nothing but its own campgrounds is built on it (`lot_problem`), and no
//! road but a park road (one lane each way) or a trail crosses it
//! (`national_park_road_refusal`). Laid out over its lots: lookouts at the
//! best views (high ground, cliff edges), cabins to rent, a visitor centre
//! and car park at the entrance. Rangers are jobs on its park building,
//! filled by the job search like any job and paid by the city. Locals
//! visit it as a park; tourists come for its scenery (a sight,
//! `AttractionKind::NationalPark`); both pay the entry fee to the city, and
//! tourists may book a cabin as their bed.

use super::*;
use crate::landscape::cliffs::CLIFF_SLOPE;
use crate::wild::{self as wd, NationalPark};

impl World {
    /// The National Parks' lots now: each park (`World::parks`) with lots
    /// marked National Park, by its anchor.
    fn national_park_lots(&self) -> std::collections::BTreeMap<BuildingId, Vec<LotId>> {
        let mut now = std::collections::BTreeMap::new();
        for (anchor, s) in &self.parks.parks {
            let mut lots: Vec<LotId> = s.lots.iter().copied().filter(|l| self.lots.get(*l).is_some_and(|x| x.shore.national)).collect();
            if !lots.is_empty() {
                lots.sort();
                now.insert(*anchor, lots);
            }
        }
        now
    }

    /// The National Parks now: each park (`World::parks`) with lots
    /// marked National Park, laid out again when its lots change; rangers
    /// set on its building. Hourly, from `step_wild`.
    pub(super) fn refresh_national_parks(&mut self) {
        let now = self.national_park_lots();
        // Gone: their rangers' jobs too.
        let gone: Vec<BuildingId> = self.wild.parks.keys().copied().filter(|a| !now.contains_key(a)).collect();
        for a in gone {
            self.wild.parks.remove(&a);
            if let Some(b) = self.buildings.get_mut(a) {
                b.rangers = 0;
                b.recompute_capacity();
            }
        }
        for (anchor, lots) in now {
            if self.wild.parks.get(&anchor).is_none_or(|p| p.lots != lots) {
                self.relayout_national_park(anchor, &lots);
            }
        }
    }

    /// [r37-wild] (item 45) Lay every National Park out again on its
    /// lots' trails as they are now (`World::plan_park_grounds`, after the
    /// trails are planned again). Parks not yet listed wait for the hourly
    /// [`World::refresh_national_parks`].
    pub(super) fn relayout_national_parks(&mut self) {
        if self.wild.parks.is_empty() {
            return;
        }
        let now = self.national_park_lots();
        let anchors: Vec<BuildingId> = self.wild.parks.keys().copied().collect();
        for anchor in anchors {
            // Its lots as the park list has them (a park just cut anew keeps
            // its old lots until the hourly refresh lists the new ones).
            let lots = now.get(&anchor).cloned().unwrap_or_else(|| self.wild.parks[&anchor].lots.clone());
            self.relayout_national_park(anchor, &lots);
        }
    }

    /// Lay National Park `anchor` out over `lots`, keeping its books, and
    /// set its rangers.
    fn relayout_national_park(&mut self, anchor: BuildingId, lots: &[LotId]) {
        let book = self.wild.parks.remove(&anchor).map(|p| p.book).unwrap_or_default();
        let park = wd::NationalPark { book, ..self.lay_national_park(lots) };
        if let Some(b) = self.buildings.get_mut(anchor) {
            b.rangers = park.rangers;
            b.recompute_capacity();
        }
        self.wild.parks.insert(anchor, park);
    }

    /// Lay out a National Park over `lots`: its scenery, lookouts, cabins,
    /// visitor centre and car park, rangers.
    pub(in crate::world) fn lay_national_park(&self, lots: &[LotId]) -> NationalPark {
        let land = &self.landscape;
        let polys: Vec<&Lot> = lots.iter().filter_map(|l| self.lots.get(*l)).collect();
        let area: f32 = polys.iter().map(|l| l.area()).sum();
        // Sample the park on a 20 m grid, inside its lots, off their edges.
        let mut pts: Vec<Vec2> = Vec::new();
        for l in &polys {
            let (lo, hi) = crate::geom::bounds(&l.polygon);
            let mut y = lo.y + 10.0;
            while y < hi.y {
                let mut x = lo.x + 10.0;
                while x < hi.x {
                    let p = Vec2::new(x, y);
                    if point_in_polygon(p, &l.polygon) && crate::geom::distance_to_outline(p, &l.polygon) > 8.0 && !land.is_water(p) {
                        pts.push(p);
                    }
                    x += 20.0;
                }
                y += 20.0;
            }
        }
        let flat = land.is_flat();
        let h = |p: Vec2| if flat { 0.0 } else { land.height(p) };
        // A point's view: how far it stands above the ground round it
        // (out to 150 m), more at a cliff's edge.
        let view = |p: Vec2| -> (f32, f32) {
            let here = h(p);
            let mut lowest = (f32::MAX, Vec2::X);
            let mut sum = 0.0;
            for k in 0..12 {
                let d = Vec2::from_angle(k as f32 / 12.0 * std::f32::consts::TAU);
                let q = h(p + d * 150.0);
                sum += q;
                if q < lowest.0 {
                    lowest = (q, d);
                }
            }
            let rise = here - sum / 12.0;
            let edge = if flat { 0.0 } else { (1..=3).map(|k| land.natural_slope(p + lowest.1 * 12.0 * k as f32)).fold(0.0f32, f32::max) };
            let cliff = crate::geom::smoothstep(CLIFF_SLOPE * 0.8, CLIFF_SLOPE * 1.5, edge);
            (rise + 30.0 * cliff, lowest.1.to_angle())
        };
        let mut scored: Vec<(f32, Vec2, f32)> = pts.iter().map(|&p| {
            let (s, facing) = view(p);
            (s, p, facing)
        }).collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.x.total_cmp(&b.1.x)).then(a.1.y.total_cmp(&b.1.y)));
        let want_lookouts = (1 + (area / 100_000.0) as usize).min(6);
        let mut lookouts: Vec<(Vec2, f32)> = Vec::new();
        for (_, p, f) in &scored {
            if lookouts.len() >= want_lookouts {
                break;
            }
            if lookouts.iter().all(|(q, _)| q.distance(*p) > 140.0) {
                lookouts.push((*p, *f));
            }
        }
        // The entrance: the park's gate on a street (its biggest lot with a
        // way in), the visitor centre just inside, the car park beside it.
        let gate_lot = polys.iter().filter(|l| l.car_access()).max_by(|a, b| a.area().total_cmp(&b.area())).or(polys.first()).copied();
        let (visitor_centre, car_park) = match gate_lot {
            Some(l) => {
                let gate = l.car_point;
                let inward = (l.center - gate).normalize_or_zero();
                let side = inward.perp();
                let vc = gate + inward * 18.0;
                let cp = gate + inward * 14.0 + side * 30.0;
                let cp = if point_in_polygon(cp, &l.polygon) { cp } else { gate + inward * 14.0 - side * 30.0 };
                (Some((vc, (-inward).to_angle())), Some((cp, inward.to_angle())))
            }
            None => (None, None),
        };
        // Cabins on gentle ground near the trails, away from the gate.
        let trails: Vec<&Vec<Vec2>> = polys.iter().filter_map(|l| l.park.as_ref()).flat_map(|p| p.paths.iter()).collect();
        let near_trail = |p: Vec2| trails.is_empty() || trails.iter().any(|w| w.windows(2).any(|s| crate::geom::project_on_segment(p, s[0], s[1]).1.distance(p) < 45.0));
        let on_trail = |p: Vec2| trails.iter().any(|w| w.windows(2).any(|s| crate::geom::project_on_segment(p, s[0], s[1]).1.distance(p) < 6.0));
        let want_cabins = ((area / 60_000.0) as usize).clamp(2, 10);
        let mut cabins: Vec<(Vec2, f32)> = Vec::new();
        let mut gentle: Vec<(u64, Vec2)> = pts
            .iter()
            .filter(|p| flat || land.natural_slope(**p) < 0.25)
            .filter(|p| near_trail(**p) && !on_trail(**p))
            .filter(|p| visitor_centre.is_none_or(|(v, _)| v.distance(**p) > 60.0) && lookouts.iter().all(|(q, _)| q.distance(**p) > 40.0))
            .map(|p| (crate::hash::mix((p.x.to_bits() as u64) << 32 | p.y.to_bits() as u64, 0xCAB1), *p))
            .collect();
        gentle.sort_by_key(|g| g.0);
        for (_, p) in gentle {
            if cabins.len() >= want_cabins {
                break;
            }
            if cabins.iter().all(|(q, _)| q.distance(p) > 55.0) {
                let facing = lookouts.first().map_or(0.0, |(q, _)| (*q - p).to_angle());
                cabins.push((p, facing));
            }
        }
        NationalPark {
            lots: lots.to_vec(),
            area,
            visitor_centre,
            car_park,
            lookouts,
            cabins,
            scenery: self.scenery_of(&pts),
            rangers: ((area / wd::RANGER_AREA).ceil() as u16).clamp(wd::MIN_RANGERS, wd::MAX_RANGERS),
            ..NationalPark::default()
        }
    }

    /// [r34-wild] The scenery of ground sampled at `pts`, 0..1: the fall of
    /// the land across it, its cliffs, bare rock, woods and water.
    pub(in crate::world) fn scenery_of(&self, pts: &[Vec2]) -> f32 {
        let land = &self.landscape;
        if pts.is_empty() || land.is_flat() {
            return 0.15;
        }
        let step = (pts.len() / 400).max(1);
        let sample: Vec<Vec2> = pts.iter().step_by(step).copied().collect();
        let n = sample.len() as f32;
        let hs: Vec<f32> = sample.iter().map(|p| land.height(*p)).collect();
        let relief = hs.iter().copied().fold(f32::MIN, f32::max) - hs.iter().copied().fold(f32::MAX, f32::min);
        let cliffs = sample.iter().filter(|p| land.natural_slope(**p) > CLIFF_SLOPE).count() as f32 / n;
        let (mut trees, mut bare) = (0.0, 0.0);
        for p in &sample {
            trees += self.wild_density_at(*p);
            if let Some(c) = land.site_cover(*p) {
                bare += matches!(c.class, crate::landscape::LandClass::Bare | crate::landscape::LandClass::Snow) as u8 as f32;
            }
        }
        let water = sample.iter().filter(|p| land.water_distance(**p) < 120.0).count() as f32 / n;
        let s = 0.35 * (relief / 180.0).min(1.0) + 0.25 * (cliffs * 4.0).min(1.0) + 0.2 * (trees / n).min(1.0) + 0.1 * (bare / n * 2.0).min(1.0) + 0.1 * (water * 2.0).min(1.0);
        s.clamp(0.0, 1.0)
    }

    /// [r37-wild] (item 57) A National Park's name: its park's
    /// (`World::parks`, the one name a park has), else its building's.
    pub fn national_park_name(&self, anchor: BuildingId) -> String {
        self.parks.of(anchor).map(|s| s.name.clone()).or_else(|| self.buildings.get(anchor).map(|b| b.name.clone())).unwrap_or_default()
    }

    /// The National Park whose land holds `lot` (its anchor), if any.
    pub fn national_park_of_lot(&self, lot: LotId) -> Option<BuildingId> {
        self.wild.parks.iter().find(|(_, p)| p.lots.contains(&lot)).map(|(a, _)| *a)
    }

    /// The National Park a park building belongs to (its anchor).
    pub fn national_park_of(&self, b: BuildingId) -> Option<BuildingId> {
        let lot = self.buildings.get(b)?.lot;
        self.national_park_of_lot(lot)
    }

    /// [r34-wild] Someone came into a National Park through `b` (a park
    /// building of it): the entry fee to the city, counted.
    pub(super) fn national_park_entry(&mut self, payer: Account, b: BuildingId, tourist: bool) {
        let Some(anchor) = (if self.wild.parks.contains_key(&b) { Some(b) } else { self.national_park_of(b) }) else { return };
        let paid = self.pay_city(payer, Flow::Tickets, wd::ENTRY_FEE, Some(Item::Building(anchor)));
        if let Some(p) = self.wild.parks.get_mut(&anchor) {
            p.book.visit(tourist, paid);
        }
    }

    /// [r34-wild] All the beds in a National Park's cabins (`b` its
    /// anchor; two to a cabin), taken or not; None for anything else.
    /// (`World::lodging` offers them all: guests are counted against the
    /// beds by `hotels`.)
    pub fn park_cabin_beds(&self, b: BuildingId) -> Option<u16> {
        let p = self.wild.parks.get(&b)?;
        if p.cabins.is_empty() || !self.buildings.get(b).is_some_and(|x| x.operating()) {
            return None;
        }
        Some(p.cabins.len() as u16 * 2)
    }

    /// A tourist's night in a park cabin to the city, at `price` (a bed:
    /// `World::lodging`, half a cabin of [`wd::CABIN_FEE`]).
    pub(super) fn park_cabin_night(&mut self, tourist: crate::tourism::TouristId, b: BuildingId, price: f32) -> f32 {
        let paid = self.pay_city(Account::Tourist(tourist), Flow::Tickets, price, Some(Item::Building(b)));
        if let Some(p) = self.wild.parks.get_mut(&b) {
            p.book.take(paid);
        }
        paid
    }

    /// [r34-wild] The National Parks as sights: the best lookout is where
    /// visitors stand; the pull by the scenery and the size.
    pub(super) fn national_park_attractions(&self) -> Vec<crate::tourism::Attraction> {
        self.wild
            .parks
            .iter()
            .filter(|(a, _)| self.buildings.get(**a).is_some_and(|b| b.operating()))
            .filter_map(|(a, p)| {
                let pos = p.lookouts.first().map(|l| l.0).or(p.visitor_centre.map(|v| v.0))?;
                let score = national_park_score(p.scenery, p.area);
                Some(crate::tourism::Attraction { kind: crate::tourism::AttractionKind::NationalPark, name: self.national_park_name(*a), pos, building: Some(*a), score })
            })
            .collect()
    }

    /// [r34-wild] Why a way may not be laid through a National Park: only
    /// park roads (a lane each way at most) and trails cross it, at grade
    /// (a tunnel under it is fine).
    /// Park roads are roads of one lane each way (or a single lane): an
    /// ordinary two-lane street counts as one, as the two-lane roads
    /// through real National Parks; wider roads and railways are refused.
    pub(crate) fn national_park_road_refusal(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Option<String> {
        if self.wild.parks.is_empty() || spec.kind == crate::roads::RoadKind::Path {
            return None;
        }
        let rail = spec.kind == crate::roads::RoadKind::Rail;
        if !rail && spec.lanes_fwd + spec.lanes_bwd <= 2 {
            return None;
        }
        let lots: Vec<&Lot> = self.wild.parks.values().flat_map(|p| p.lots.iter()).filter_map(|l| self.lots.get(*l)).collect();
        for i in 0..points.len().saturating_sub(1) {
            let below = |k: usize| levels.get(k).copied().unwrap_or(0.0) <= -crate::roads::TUNNEL_LEVEL.abs();
            if below(i) && below(i + 1) {
                continue;
            }
            let (a, b) = (points[i], points[i + 1]);
            let n = ((a.distance(b) / 8.0).ceil() as usize).max(1);
            for k in 0..=n {
                let p = a.lerp(b, k as f32 / n as f32);
                if let Some(l) = lots.iter().find(|l| point_in_polygon(p, &l.polygon)) {
                    let name = self.national_park_of_lot(self.lots.iter().find(|(_, x)| std::ptr::eq(*x, *l)).map(|(id, _)| id).unwrap_or_default()).map(|a| self.national_park_name(a)).unwrap_or_default();
                    return Some(format!("{name} is a National Park: only park roads (one lane each way: a two-lane street is one) and trails cross it{}", if rail { "; take the railway round it or under it" } else { "; draw a narrower road, or go round it" }));
                }
            }
        }
        None
    }

    /// [r34-wild] A National Park for the inspector and the API (`b` any
    /// of its park buildings).
    pub fn national_park_report(&self, b: BuildingId) -> Option<wd::ParkReport> {
        let anchor = self.national_park_of(b).or_else(|| self.wild.parks.contains_key(&b).then_some(b))?;
        let p = self.wild.parks.get(&anchor)?;
        let ab = self.buildings.get(anchor)?;
        let cabin_guests = self.tourism.tourists.values().filter(|t| t.commuter.is_none() && t.hotel == anchor).count() as u16;
        let camps: Vec<BuildingId> = self.wild.campgrounds.iter().filter(|(c, _)| self.buildings.get(**c).is_some_and(|x| p.lots.contains(&x.lot) || p.lots.iter().any(|l| self.lots.get(*l).is_some_and(|ll| point_in_polygon(self.lots.get(x.lot).map_or(Vec2::splat(f32::MAX), |q| q.center), &ll.polygon))))).map(|(c, _)| *c).collect();
        Some(wd::ParkReport {
            name: self.national_park_name(anchor),
            anchor,
            lots: p.lots.len() as u16,
            area_ha: p.area / 10_000.0,
            scenery: p.scenery,
            pull: national_park_score(p.scenery, p.area),
            rangers_wanted: p.rangers,
            rangers: (ab.workers.len() as u16).saturating_sub(1).min(p.rangers),
            lookouts: p.lookouts.len() as u16,
            cabins: p.cabins.len() as u16,
            cabin_guests,
            campgrounds: camps.len() as u16,
            visitor_centre: p.visitor_centre.map(|v| [v.0.x, v.0.y]),
            visitors_today: p.book.visitors_today(),
            visitors_yesterday: p.book.visitors_yesterday(),
            tourists_today: p.book.tourists_today,
            entry_fee: wd::ENTRY_FEE,
            cabin_fee: wd::CABIN_FEE,
            fees_today: p.book.takings_today,
            fees_yesterday: p.book.takings_yesterday,
            fees_total: p.book.takings_total,
            fire_risk: self.wild.risk,
            campfire_ban: self.wild.ban,
            fires_burning: self.wild.fires.iter().filter(|f| !f.out).count() as u16,
        })
    }

    /// At midnight: the parks' and campgrounds' books roll over.
    pub(super) fn daily_wild(&mut self) {
        self.daily_camping();
        self.regrow_trees();
        for p in self.wild.parks.values_mut() {
            p.book.roll();
        }
    }
}

/// [r34-wild] A National Park's pull on visitors: its scenery, and its
/// size (a bigger park holds more to see), as the landmarks' 5-20.
pub fn national_park_score(scenery: f32, area: f32) -> f32 {
    (2.0 + 18.0 * scenery * (area / 200_000.0).sqrt().min(1.5)).min(28.0)
}
