//! Homelessness and skid row. A household evicted for rent it cannot pay,
//! with no cheaper home in town and no money left, mostly stays on the
//! street instead of leaving (`World::become_homeless`, hooked into the
//! daily household round); so does anyone whose home was pulled down with
//! nowhere to go. They camp where land is cheapest: tents, tarps and
//! shopping carts on the pavement of run-down streets and on derelict
//! vacant lots, a few households to a camp; households with a car live in
//! it, an old van or RV parked at the kerb. Camps grow as people arrive and
//! shrink as they leave; they pull the land value around them down.
//!
//! Nothing harsh happens to them. They still earn gig money (or keep a
//! job), get a charity meal when hungry, and walk back to their camp for
//! the night. They are housed again by the ordinary daily search as soon as
//! something they can afford is free (so zoning cheap housing empties the
//! camps), and outreach from a nearby clinic or police post finds some of
//! them a place a little above what they could manage alone. After long
//! enough on the street some give up on the town.

use crate::citizens::{Activity, CitizenId, HouseholdId, Purpose};
use crate::land_value::LandValueBuilder;
use crate::services::ServiceKind;
use crate::zoning::{LandUse, LotId};
use crate::World;
use glam::Vec2;
use rand::Rng;
use serde::{Deserialize, Serialize};

// ── balance ────────────────────────────────────────────────────────────────

/// Land value below which people camp on a street or a vacant lot (and the
/// renderer shows the camp).
pub const SKID_ROW_LV: f32 = 0.36;
/// [r5-layered] Under a raised road people shelter on dearer land than
/// out in the open (the deck keeps the rain off; Harvey: "usually in
/// poorer areas but all over"): a camp pitches in a bay under a deck
/// below this land value, and counts it this many metres nearer.
pub const UNDER_CAMP_LV: f32 = 0.52;
pub const UNDER_CAMP_PULL: f32 = 140.0;
/// Share of evicted households with nowhere to go who stay on the street
/// rather than leave town.
pub const STAY_SHARE: f32 = 0.7;
/// Households a camp holds; a newcomer joins one within `CAMP_REACH` of
/// where they lived, else starts one at least `CAMP_GAP` from the others.
pub const CAMP_CAP: usize = 6;
pub const CAMP_REACH: f32 = 260.0;
pub const CAMP_GAP: f32 = 24.0;
/// Chance a household with a car lives in it (an RV or van at the kerb).
pub const RV_SHARE: f32 = 0.75;
/// RVs park at least this far apart.
pub const RV_GAP: f32 = 10.0;
/// [pt-growth] At most this many RVs within `RV_CLUSTER_RADIUS` of a new
/// one: a fresh cheap street fills a few at a time, not with a row of ten.
pub const RV_CLUSTER: usize = 2;
pub const RV_CLUSTER_RADIUS: f32 = 60.0;
/// [pt-growth] An RV pulls up between half an hour and this many minutes
/// after its household lost its home (a hash of the household).
pub const RV_ARRIVAL_SPREAD: u64 = 14 * 60;
/// [feat/pt-ux] Days an abandoned camper or van stands before the city's
/// tow contractor hauls it off.
pub const RV_ABANDONED_DAYS: u64 = 3;
/// [feat/pt-ux] Ticks from the player's tow order to the van being gone.
pub const RV_TOW_TICKS: u64 = 3 * 60;
/// A charity meal brings a hungry homeless person back to this satiety.
pub const MEAL_SATIETY: f32 = 0.75;
pub const MEAL_COST: f32 = 3.0;
/// Daily chance outreach (a clinic or police post covering the camp) finds
/// a household a home with rent up to `OUTREACH_SHARE` of its income.
pub const OUTREACH_CHANCE: f32 = 0.25;
pub const OUTREACH_SHARE: f32 = 0.7;
/// Days on the street before some leave town, and the daily chance then.
pub const GIVE_UP_DAYS: u64 = 10;
pub const GIVE_UP_CHANCE: f32 = 0.12;
/// Land value a camp takes off its surroundings per tent (radius `CAMP_LV_RADIUS`).
pub const CAMP_LV: f32 = 0.012;
pub const CAMP_LV_RADIUS: f32 = 90.0;
/// Night: homeless people head back to their camp from this hour and stay
/// until `WAKE_HOUR`.
pub const NIGHT_HOUR: u64 = 21;
pub const WAKE_HOUR: u64 = 7;

/// [fix/buildings-ui] Whether a camp's tents (laid along `dir` round its
/// spot) stand on a way at ground level: a street, path or track through
/// it, not a bridge or viaduct over it (camping under an overpass is
/// allowed) nor a tunnel under it.
pub fn camp_on_way(roads: &crate::roads::RoadNetwork, pos: Vec2, dir: Vec2, out: Vec2) -> bool {
    let out = if out.length_squared() > 1e-6 { out.normalize() } else { dir.perp() };
    let spots = [pos, pos + dir * 5.0, pos - dir * 5.0, pos + out * 5.0, pos - out * 5.0];
    roads.segments_in_box(pos - Vec2::splat(40.0), pos + Vec2::splat(40.0)).any(|sid| {
        let sg = roads.segment(sid);
        if !sg.alive || sg.tunnel || sg.bridge || sg.viaduct {
            return false;
        }
        let (a, b) = roads.segment_points(sid);
        spots.iter().any(|p| crate::roads::project_on_segment(*p, a, b).1.distance(*p) < sg.half_width() + 1.0)
    })
}

/// A camp: tents on a pavement or a vacant lot.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Camp {
    pub id: u32,
    pub pos: Vec2,
    /// Along the kerb (or the lot front), for laying the tents out.
    pub dir: Vec2,
    /// The vacant lot it is on, or the lot whose pavement it lines (None:
    /// an unzoned parcel).
    pub lot: Option<LotId>,
    /// Towards the street.
    #[serde(default)]
    pub out: Vec2,
    /// On a pavement (else on a vacant lot).
    pub sidewalk: bool,
    pub households: Vec<HouseholdId>,
    /// People living here, refreshed hourly.
    pub people: u16,
    pub founded: u64,
    /// [r5-layered] In a bay under a raised road (`crate::undercroft`):
    /// tents in a row under the deck, out of the rain.
    #[serde(default)]
    pub under: bool,
}

impl Camp {
    /// Tents for the people here (two to a tent, at most ten).
    pub fn tents(&self) -> u8 {
        (self.people as u32).div_ceil(2).clamp(1, 10) as u8
    }
}

/// [K31] Where on a vacant lot a camp pitches, and the way its tents run:
/// not square on the lot's centre (a street of vacant lots read as a neat
/// parade of identical camps) but somewhere between the centre and one of
/// the lot's corners, turned a little off the street, from a hash of the
/// lot (deterministic, no RNG draw).
pub fn camp_pitch(l: &crate::zoning::Lot, id: LotId, along: Vec2) -> (Vec2, Vec2) {
    use slotmap::Key;
    let h = crate::hash::mix(id.data().as_ffi(), 0xCA4F_51DE);
    let unit = |k: u32| ((h >> k) & 0xFFFF) as f32 / 65535.0;
    let turn = (unit(32) - 0.5) * 1.1;
    let dir = Vec2::from_angle(turn).rotate(along);
    let n = l.polygon.len();
    if n < 3 {
        return (l.center, dir);
    }
    let corner = l.polygon[(h as usize >> 3) % n];
    // Not right up against the corner: tents need the room.
    for t in [0.2 + 0.4 * unit(16), 0.25, 0.1] {
        let p = l.center.lerp(corner, t);
        if l.contains(p) && crate::geom::distance_to_outline(p, &l.polygon) > 3.0 {
            return (p, dir);
        }
    }
    (l.center, dir)
}

/// [r46-estates] The pitch beside a building nobody finishes, whose walls
/// are `walls`: a corner of its yard with room for a few tents between the
/// wall and the fence. None: no room.
fn pitch_beside(l: &crate::zoning::Lot, id: LotId, along: Vec2, walls: &[Vec2]) -> Option<(Vec2, Vec2)> {
    use crate::geom::{distance_to_outline, point_in_polygon};
    use slotmap::Key;
    let n = l.polygon.len();
    let first = crate::hash::mix(id.data().as_ffi(), 0xCA4F_51DE) as usize % n.max(1);
    let room = |p: &Vec2| l.contains(*p) && distance_to_outline(*p, &l.polygon) > 2.5 && !point_in_polygon(*p, walls) && distance_to_outline(*p, walls) > 2.5;
    let corners = (0..n).map(|k| l.polygon[(first + k) % n]);
    corners.flat_map(|q| [0.75, 0.65, 0.85].map(|t| l.center.lerp(q, t))).find(room).map(|p| (p, along))
}

/// A household living in its vehicle at the kerb.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rv {
    pub household: HouseholdId,
    pub pos: Vec2,
    pub heading: f32,
    pub seed: u64,
    /// A camper (true) or an old van.
    pub camper: bool,
    /// [feat/pt-ux] Left at the kerb when its household left town: the
    /// tick it was abandoned. It stands, shabby, until it is towed.
    #[serde(default)]
    pub abandoned: Option<u64>,
    /// [feat/pt-ux] When the tow truck takes it (the player's order, or an
    /// abandoned van's turn).
    #[serde(default)]
    pub tow_at: Option<u64>,
    /// [pt-growth] The tick it pulls up at the kerb: households put out on
    /// the same night drive round for a while and arrive one by one, not
    /// all in the same second. 0 (older saves): parked already.
    #[serde(default)]
    pub parked_tick: u64,
}

impl Rv {
    /// Standing at its kerb by `tick` (drawn, felt by the land value).
    pub fn parked(&self, tick: u64) -> bool {
        tick >= self.parked_tick
    }

    /// Someone still lives in it.
    pub fn lived_in(&self) -> bool {
        self.abandoned.is_none()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HomelessStats {
    pub evicted_today: u32,
    pub evicted_total: u32,
    /// [r21-homeless] Households given notice to leave (arrears or a
    /// redevelopment), today and in all.
    pub notices_today: u32,
    pub notices_total: u32,
    pub rehoused_today: u32,
    pub rehoused_total: u32,
    pub outreach_total: u32,
    pub meals_today: u32,
    pub left_town_total: u32,
    /// Households with nowhere to camp (no cheap land in town).
    pub sleeping_rough: u32,
    /// Camps at the last three midnights, newest last.
    pub camps_history: Vec<u32>,
    pub people_history: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Homeless {
    pub camps: Vec<Camp>,
    pub rvs: Vec<Rv>,
    pub next_camp: u32,
    /// Households on the street and since when.
    pub since: Vec<(HouseholdId, u64)>,
    /// Where an evicted household lived, so it camps nearby.
    pub origin: Vec<(HouseholdId, Vec2)>,
    /// [r42-hkbugs] Households whose building was taken from under them
    /// this tick: they look for a home at once (`World::rehouse_displaced`).
    pub displaced: Vec<HouseholdId>,
    pub stats: HomelessStats,
}

impl Homeless {
    pub fn camp_of(&self, h: HouseholdId) -> Option<&Camp> {
        self.camps.iter().find(|c| c.households.contains(&h))
    }

    pub fn rv_of(&self, h: HouseholdId) -> Option<&Rv> {
        self.rvs.iter().find(|r| r.household == h && r.lived_in())
    }

    /// [feat/pt-ux] The camper or van with this seed (its stable id).
    pub fn rv(&self, seed: u64) -> Option<&Rv> {
        self.rvs.iter().find(|r| r.seed == seed)
    }

    /// Where a homeless household sleeps.
    pub fn bed_of(&self, h: HouseholdId) -> Option<Vec2> {
        self.rv_of(h).map(|r| r.pos).or_else(|| self.camp_of(h).map(|c| c.pos))
    }

    pub fn households(&self) -> usize {
        self.since.len()
    }

    /// Camps growing: more now than at the midnight two days ago.
    pub fn growing(&self) -> bool {
        let h = &self.stats.camps_history;
        h.len() >= 2 && (self.camps.len() as u32) > h[0] && self.camps.len() >= 2
    }
}

/// A place to camp.
struct Spot {
    pos: Vec2,
    dir: Vec2,
    out: Vec2,
    lot: Option<LotId>,
    sidewalk: bool,
    under: bool,
}

impl World {
    /// Hook from the daily household round: an evicted household with no
    /// cheaper home and no money stays on the street (true) rather than
    /// leaving town (false: the caller emigrates it).
    pub fn become_homeless(&mut self, hid: HouseholdId) -> bool {
        if !self.config.society {
            return false;
        }
        let Some(hh) = self.households.get(hid) else { return false };
        let home = hh.home;
        let at = home.and_then(|h| self.building_lot(h)).map(|l| l.center);
        let Some(at) = at else { return false };
        // Nowhere cheap enough to camp: they leave as before.
        if self.camp_spots().is_empty() {
            return false;
        }
        if self.society_rng().random::<f32>() >= STAY_SHARE {
            return false;
        }
        self.evict(hid, "Evicted from {}. Nothing in town we can afford.");
        self.society.homeless.origin.retain(|o| o.0 != hid);
        self.society.homeless.origin.push((hid, at));
        self.society.homeless.stats.evicted_today += 1;
        self.society.homeless.stats.evicted_total += 1;
        self.settle_homeless(hid);
        true
    }

    /// Put a household on the street now, whatever its rent (the remote
    /// API's `society {action: "evict"}`, for trying skid row out). False if
    /// it had no home.
    pub fn force_homeless(&mut self, hid: HouseholdId) -> bool {
        let Some(at) = self.households.get(hid).and_then(|h| h.home).and_then(|b| self.building_lot(b)).map(|l| l.center) else { return false };
        self.evict(hid, "Evicted from {}. The landlord changed the locks.");
        self.society.homeless.origin.retain(|o| o.0 != hid);
        self.society.homeless.origin.push((hid, at));
        self.society.homeless.stats.evicted_today += 1;
        self.society.homeless.stats.evicted_total += 1;
        self.settle_homeless(hid);
        true
    }

    /// [r21-homeless] Give a household notice to leave its home in
    /// `EVICTION_NOTICE_DAYS`. Its members hear it ("notice given", not
    /// "evicted"); it stays and looks for a home meanwhile.
    pub fn give_notice(&mut self, hid: HouseholdId, reason: crate::citizens::NoticeReason) {
        let (tick, today) = (self.clock.tick, self.clock.day());
        let Some(hh) = self.households.get_mut(hid) else { return };
        if hh.notice.is_some() || hh.home.is_none() {
            return;
        }
        let ends_day = today + crate::citizens::EVICTION_NOTICE_DAYS;
        hh.notice = Some(crate::citizens::EvictionNotice { given_day: today, ends_day, reason });
        let name = hh.home.and_then(|b| self.buildings.get(b)).map(|b| b.name.clone()).unwrap_or_default();
        let members = hh.members.clone();
        let days = crate::citizens::EVICTION_NOTICE_DAYS;
        let note = match reason {
            crate::citizens::NoticeReason::Arrears => format!("Notice given at {name}: behind on the rent, {days} days to find somewhere."),
            crate::citizens::NoticeReason::Redevelopment => format!("Notice given at {name}: the landlord is pulling it down, {days} days to find somewhere."),
        };
        for m in members {
            let Some(c) = self.citizens.get_mut(m) else { continue };
            c.thought = format!("{days} days' notice. Need a new place, fast.");
            c.remember(tick, note.clone());
            self.concerns.heard(m, c, crate::concerns::Concern::Housing, 0.6);
        }
        self.society.homeless.stats.notices_today += 1;
        self.society.homeless.stats.notices_total += 1;
    }

    /// [r21-homeless] A landlord who wants `bid` empty: true when it may be
    /// cleared now (nobody lives there, or their notice has run out);
    /// otherwise every household in it is given notice (once) and it waits.
    pub fn notice_cleared(&mut self, bid: crate::buildings::BuildingId) -> bool {
        let today = self.clock.day();
        let Some(b) = self.buildings.get(bid) else { return true };
        if b.land_use != LandUse::Residential || b.households.is_empty() {
            return true;
        }
        if let Some(end) = b.notice_until {
            return today >= end;
        }
        let households = b.households.clone();
        self.buildings[bid].notice_until = Some(today + crate::citizens::EVICTION_NOTICE_DAYS);
        for h in households {
            self.give_notice(h, crate::citizens::NoticeReason::Redevelopment);
        }
        false
    }

    /// [r21-homeless] The landlord's plan for `bid` is off: its notice is
    /// withdrawn and it lets homes again.
    pub fn withdraw_notice(&mut self, bid: crate::buildings::BuildingId) {
        let Some(b) = self.buildings.get_mut(bid) else { return };
        // [r25-tall] The developer's offer goes with it.
        b.redev_offer = None;
        if b.notice_until.take().is_none() {
            return;
        }
        for h in b.households.clone() {
            if let Some(hh) = self.households.get_mut(h).filter(|hh| hh.notice.is_some_and(|n| n.reason == crate::citizens::NoticeReason::Redevelopment)) {
                hh.notice = None;
            }
        }
    }

    /// Put a household out of its home onto the street.
    pub fn evict(&mut self, hid: HouseholdId, template: &str) {
        let tick = self.clock.tick;
        let Some(hh) = self.households.get(hid) else { return };
        // [ledger] The arrears are written off: the landlord takes the loss.
        let debt = (-hh.money).max(0.0);
        if debt > 0.0 {
            let landlord = hh.home.map_or(crate::bank::Account::Outside, |b| self.landlord_of(b));
            self.transfer(landlord, crate::bank::Account::Household(hid), debt, crate::bank::Kind::Rent);
        }
        let Some(hh) = self.households.get_mut(hid) else { return };
        let old = hh.home.take();
        hh.rent_stress_days = 0;
        hh.notice = None;
        let members = hh.members.clone();
        let name = old.and_then(|o| self.buildings.get(o)).map(|b| b.name.clone()).unwrap_or_default();
        if let Some(b) = old.and_then(|o| self.buildings.get_mut(o)) {
            b.households.retain(|&h| h != hid);
            b.residents.retain(|c| !members.contains(c));
        }
        for m in members {
            let at_home = self.citizens.get(m).is_some_and(|c| c.inside.is_some() && c.inside == old);
            if at_home {
                self.society_leave_building(m);
            }
            let Some(c) = self.citizens.get_mut(m) else { continue };
            c.home = None;
            c.rent_stress_days = 0;
            c.mood = (c.mood - 0.15).max(0.0);
            c.thought = "Everything we own fits in a cart now.".to_string();
            c.remember(tick, template.replace("{}", &name));
            self.concerns.heard(m, c, crate::concerns::Concern::Displacement, 0.8);
            if matches!(c.activity, Activity::AtHome) {
                c.activity = Activity::Idle;
            }
            c.next_decision_tick = c.next_decision_tick.min(tick + 5);
        }
    }

    /// Cheap sidewalks, vacant lots, sites of an estate whose money ran out
    /// and unzoned rough parcels by a road, in lot then parcel order.
    fn camp_spots(&self) -> Vec<Spot> {
        let mut out = Vec::new();
        let deserted = self.deserted_sites();
        for (id, l) in self.lots.iter() {
            if !l.usable() || l.land_use == LandUse::Park || self.under_facility(l.center) {
                continue;
            }
            if self.land_value.at(l.center) >= SKID_ROW_LV {
                continue;
            }
            let along = (l.front_edge[1] - l.front_edge[0]).normalize_or_zero();
            match l.building {
                None if !self.services.is_rubble(id) => {
                    let (pos, dir) = camp_pitch(l, id, along);
                    out.push(Spot { pos, dir, out: l.front_dir, lot: Some(id), sidewalk: false, under: false })
                }
                // [r46-estates] Behind the fence too, once nobody works there.
                Some(b) if deserted.contains_key(&b) => {
                    if let Some((pos, dir)) = pitch_beside(l, id, along, &deserted[&b]) {
                        out.push(Spot { pos, dir, out: l.front_dir, lot: Some(id), sidewalk: false, under: false })
                    }
                }
                // Built lots lend their sidewalk, if it is on a street.
                Some(_) if l.car_access() => out.push(Spot { pos: l.entrance() + l.front_dir.normalize_or_zero() * 1.5, dir: along, out: l.front_dir, lot: Some(id), sidewalk: true, under: false }),
                _ => {}
            }
        }
        // Unzoned land along a road nobody has built on.
        for p in &self.parcels.parcels {
            if p.land_use.is_some() || p.lot.is_some() || p.rough || !p.path_frontage || p.area < 60.0 {
                continue;
            }
            if self.land_value.at(p.center) >= SKID_ROW_LV || self.under_facility(p.center) {
                continue;
            }
            let along = (p.front_edge[1] - p.front_edge[0]).normalize_or_zero();
            let mid = (p.front_edge[0] + p.front_edge[1]) * 0.5;
            out.push(Spot { pos: p.center, dir: along, out: (mid - p.center).normalize_or_zero(), lot: None, sidewalk: false, under: false });
        }
        // [fix/buildings-ui] Never pitched across a way.
        out.retain(|s: &Spot| s.sidewalk || !camp_on_way(&self.roads, s.pos, s.dir, s.out));
        // [r5-layered] Bays under the raised roads (checked clear of the
        // ways below when found).
        for (pos, dir) in self.under_camp_spots() {
            out.push(Spot { pos, dir, out: dir.perp(), lot: None, sidewalk: false, under: true });
        }
        out
    }

    /// A kerb spot on a cheap street for an RV, near `near`.
    fn rv_spot(&self, near: Vec2) -> Option<(Vec2, f32)> {
        let mut best: Option<(f32, Vec2, f32)> = None;
        for l in self.lots.values() {
            if !l.usable() || !l.car_access() || self.land_value.at(l.center) >= SKID_ROW_LV {
                continue;
            }
            let Some(seg) = self.roads.try_segment(l.front_segment) else { continue };
            if !seg.is_street() || seg.fronts_nothing() {
                continue;
            }
            let (a, b) = self.roads.segment_points(l.front_segment);
            let ab = b - a;
            let t = ((l.entrance() - a).dot(ab) / ab.length_squared().max(1e-3)).clamp(0.15, 0.85);
            let q = a + ab * t;
            let side = (l.entrance() - q).normalize_or_zero();
            let p = q + side * (seg.half_width() - crate::roads::SHOULDER * 0.6);
            if self.society.homeless.rvs.iter().any(|r| r.pos.distance(p) < RV_GAP) {
                continue;
            }
            if self.society.homeless.rvs.iter().filter(|r| r.pos.distance(p) < RV_CLUSTER_RADIUS).count() >= RV_CLUSTER {
                continue;
            }
            // Parked with the traffic on that side (right-hand traffic).
            let dir = ab.normalize_or_zero();
            let right = Vec2::new(dir.y, -dir.x);
            let heading_dir = if right.dot(side) > 0.0 { dir } else { -dir };
            let d = p.distance(near);
            if best.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
                best = Some((d, p, heading_dir.y.atan2(heading_dir.x)));
            }
        }
        best.map(|(_, p, h)| (p, h))
    }

    /// Find a homeless household a place: its car, a camp nearby, or a new
    /// camp on the nearest cheap spot.
    pub(crate) fn settle_homeless(&mut self, hid: HouseholdId) {
        let tick = self.clock.tick;
        if self.society.homeless.bed_of(hid).is_some() {
            return;
        }
        let Some(hh) = self.households.get(hid) else { return };
        let members = hh.members.clone();
        let origin = self.society.homeless.origin.iter().find(|o| o.0 == hid).map(|o| o.1).or_else(|| members.first().and_then(|m| self.citizens.get(*m)).map(|c| c.pos)).unwrap_or(Vec2::ZERO);
        if !self.society.homeless.since.iter().any(|s| s.0 == hid) {
            self.society.homeless.since.push((hid, tick));
        }
        let has_car = members.iter().filter_map(|m| self.citizens.get(*m)).any(|c| c.owns_car);
        if has_car && self.society_rng().random::<f32>() < RV_SHARE {
            if let Some((pos, heading)) = self.rv_spot(origin) {
                let seed = self.society_rng().random::<u64>();
                let camper = self.society_rng().random_bool(0.55);
                use slotmap::Key;
                let parked_tick = tick + 30 + crate::hash::mix(hid.data().as_ffi(), tick) % RV_ARRIVAL_SPREAD;
                self.society.homeless.rvs.push(Rv { household: hid, pos, heading, seed, camper, abandoned: None, tow_at: None, parked_tick });
                for m in &members {
                    if let Some(c) = self.citizens.get_mut(*m) {
                        c.remember(tick, if camper { "Living in the camper now. Parked where nobody moves us on." } else { "Sleeping in the van. Could be worse." });
                    }
                }
                return;
            }
        }
        let join = self.society.homeless.camps.iter().filter(|c| c.households.len() < CAMP_CAP && c.pos.distance(origin) < CAMP_REACH).min_by(|a, b| a.pos.distance(origin).total_cmp(&b.pos.distance(origin))).map(|c| c.id);
        let id = match join {
            Some(id) => Some(id),
            None => {
                let camps = &self.society.homeless.camps;
                // [r5-layered] Under a deck counts nearer: out of the rain.
                let reach = |s: &Spot| s.pos.distance(origin) - if s.under { UNDER_CAMP_PULL } else { 0.0 };
                let spot = self.camp_spots().into_iter().filter(|s| camps.iter().all(|c| c.pos.distance(s.pos) >= CAMP_GAP)).min_by(|a, b| reach(a).total_cmp(&reach(b)));
                spot.map(|s| {
                    let h = &mut self.society.homeless;
                    let id = h.next_camp;
                    h.next_camp += 1;
                    h.camps.push(Camp { id, pos: s.pos, dir: s.dir, out: s.out, lot: s.lot, sidewalk: s.sidewalk, households: Vec::new(), people: 0, founded: tick, under: s.under });
                    id
                })
            }
        };
        match id.and_then(|id| self.society.homeless.camps.iter_mut().find(|c| c.id == id)) {
            Some(camp) => {
                camp.households.push(hid);
                camp.people += members.len() as u16;
                let ruin = !camp.sidewalk && camp.lot.and_then(|l| self.lots.get(l)).is_some_and(|l| l.building.is_some());
                for m in &members {
                    if let Some(c) = self.citizens.get_mut(*m) {
                        c.remember(tick, if ruin { "Pitched a tent behind the fence of a tower nobody finished. No crew, no guard." } else { "Pitched a tent with the others. Safer in a group." });
                    }
                }
            }
            None => self.society.homeless.stats.sleeping_rough += 1,
        }
    }

    /// [fix/buildings-ui] Camps whose ground is gone move on, their people
    /// finding a new spot (another camp nearby, or a fresh one): a lot built
    /// on or laid over an unzoned parcel, a site where the cranes turn again,
    /// a road drawn across the camp (its lot re-cut away, G16), or (`dear`,
    /// the hourly round) land that got too expensive. Called hourly and
    /// straight after road works.
    pub(crate) fn move_camps_on(&mut self, dear: bool) {
        // [r5-layered] A camp under a deck stays while its bay does.
        let bays: Vec<crate::undercroft::Bay> = if self.society.homeless.camps.iter().any(|c| c.under) { self.undercroft.bays.clone() } else { Vec::new() };
        let deserted = self.deserted_sites();
        let lv = &self.land_value;
        let lots = &self.lots;
        let roads = &self.roads;
        let h = &mut self.society.homeless;
        // [review] Lots by bounding box, for the camps on unzoned parcels
        // (a point is only inside a lot whose box holds it).
        let lot_list: Vec<&crate::zoning::Lot> = if h.camps.iter().any(|c| c.lot.is_none()) { lots.values().collect() } else { Vec::new() };
        let lot_grid = crate::geom::Grid::new(64.0, lot_list.iter().map(|l| crate::geom::bounds(&l.polygon)));
        let mut displaced: Vec<HouseholdId> = Vec::new();
        h.camps.retain(|c| {
            let ground = match c.lot {
                Some(l) => lots.get(l).is_some_and(|l| c.sidewalk || l.building.is_none_or(|b| deserted.contains_key(&b))),
                // An unzoned parcel: until a lot is laid over it.
                None => !lot_grid.in_box(c.pos, c.pos).into_iter().any(|i| lot_list[i as usize].contains(c.pos)),
            };
            // A pavement camp sits beside its street by design; tents on a
            // lot or a parcel must not be on a carriageway or a path.
            let paved_over = !c.sidewalk && camp_on_way(roads, c.pos, c.dir, c.out);
            let cheap = if c.under { lv.at(c.pos) < UNDER_CAMP_LV + 0.08 } else { lv.at(c.pos) < SKID_ROW_LV + 0.08 };
            let sheltered = !c.under || bays.iter().any(|b| b.contains(c.pos, 1.0) && matches!(b.use_, crate::undercroft::UnderUse::Bare | crate::undercroft::UnderUse::Shelter));
            let ok = (!dear || cheap) && ground && !paved_over && sheltered;
            if !ok {
                displaced.extend(c.households.iter().copied());
            }
            ok && !c.households.is_empty()
        });
        for hid in displaced {
            self.settle_homeless(hid);
        }
    }

    // ── the hourly round ───────────────────────────────────────────────────

    pub(crate) fn hourly_homeless(&mut self) {
        crate::prof_scope!("hourly_homeless");
        let tick = self.clock.tick;
        let hour = self.clock.hour();
        // Who is on the street: every household without a home that has
        // arrived (immigrants always have one).
        let homeless: Vec<HouseholdId> = self.households.iter().filter(|(_, h)| h.home.is_none() && !h.members.is_empty()).map(|(id, _)| id).collect();
        // Housed again (or gone): off the books, out of the camp.
        let h = &mut self.society.homeless;
        let before: Vec<HouseholdId> = h.since.iter().map(|s| s.0).collect();
        let mut rehoused = 0;
        // [perf] A set for the lookups below: `Vec::contains` made this
        // homeless x homeless every hour.
        let on_street: std::collections::HashSet<HouseholdId> = homeless.iter().copied().collect();
        for hid in before {
            if on_street.contains(&hid) {
                continue;
            }
            h.since.retain(|s| s.0 != hid);
            h.origin.retain(|o| o.0 != hid);
            // [feat/pt-ux] Housed again, they drive it off; gone from town,
            // one van in three is left behind at the kerb.
            let left_town = !self.households.get(hid).is_some_and(|x| x.home.is_some());
            for r in h.rvs.iter_mut().filter(|r| r.household == hid && r.lived_in()) {
                if left_town && r.seed % 3 == 0 {
                    r.abandoned = Some(tick);
                    r.tow_at = Some(tick + RV_ABANDONED_DAYS * 1440);
                }
            }
            h.rvs.retain(|r| r.household != hid || !r.lived_in());
            for c in h.camps.iter_mut() {
                c.households.retain(|x| *x != hid);
            }
            if self.households.get(hid).is_some_and(|x| x.home.is_some()) {
                rehoused += 1;
                for m in self.households[hid].members.clone() {
                    if let Some(c) = self.citizens.get_mut(m) {
                        c.remember(tick, "A roof again. Slept for twelve hours straight.");
                        c.mood = (c.mood + 0.15).min(1.0);
                    }
                }
            }
        }
        self.tow_due_rvs(tick);
        let h = &mut self.society.homeless;
        h.stats.rehoused_today += rehoused;
        h.stats.rehoused_total += rehoused;
        h.stats.sleeping_rough = 0;
        for hid in &homeless {
            self.settle_homeless(*hid);
        }
        // Camps on land that got dear or was built on move on, quietly.
        self.move_camps_on(true);
        // [K31] A camp from before pitches were spread out, square on its
        // lot's centre: moved to its own pitch.
        for c in self.society.homeless.camps.iter_mut().filter(|c| !c.sidewalk) {
            let Some(l) = c.lot.and_then(|id| self.lots.get(id).map(|l| (id, l))) else { continue };
            if l.1.building.is_none() && c.pos.distance(l.1.center) < 0.01 {
                let along = (l.1.front_edge[1] - l.1.front_edge[0]).normalize_or_zero();
                let (pos, dir) = camp_pitch(l.1, l.0, along);
                if !camp_on_way(&self.roads, pos, dir, c.out) {
                    (c.pos, c.dir) = (pos, dir);
                }
            }
        }
        // People per camp.
        let counts: Vec<u16> = self.society.homeless.camps.iter().map(|c| c.households.iter().filter_map(|h| self.households.get(*h)).map(|h| h.members.len() as u16).sum()).collect();
        for (c, n) in self.society.homeless.camps.iter_mut().zip(counts) {
            c.people = n;
        }
        // Fed, and home to the camp for the night.
        for hid in homeless {
            let Some(bed) = self.society.homeless.bed_of(hid) else { continue };
            let members = self.households.get(hid).map(|h| h.members.clone()).unwrap_or_default();
            for m in members {
                let Some(c) = self.citizens.get(m) else { continue };
                if c.satiety < crate::world::food_need::HUNGRY_NOW {
                    // [ledger] A meal at the kitchen, bought in from outside.
                    if let Some(p) = self.households.get(hid).map(|h| h.money.clamp(0.0, MEAL_COST)) {
                        self.transfer(crate::bank::Account::Household(hid), crate::bank::Account::Outside, p, crate::bank::Kind::Shopping);
                    }
                    let c = &mut self.citizens[m];
                    c.satiety = c.satiety.max(MEAL_SATIETY);
                    c.hungry_days = 0;
                    if self.society.homeless.stats.meals_today % 7 == 0 {
                        c.remember(tick, "Hot soup at the mission van. Good people.");
                    }
                    self.society.homeless.stats.meals_today += 1;
                }
                let c = &self.citizens[m];
                let night = hour >= NIGHT_HOUR || hour < WAKE_HOUR;
                if !night || self.services.in_custody(m) || self.is_patient(m) {
                    continue;
                }
                let free = matches!(c.activity, Activity::Idle | Activity::Traveling { to: None, purpose: Purpose::Wander, .. }) && c.inside.is_none();
                if !free {
                    continue;
                }
                if c.pos.distance(bed) < 12.0 {
                    // Bedded down until morning.
                    let wake = tick + ((WAKE_HOUR + 24 - hour) % 24) * 60;
                    let c = &mut self.citizens[m];
                    c.activity = Activity::Idle;
                    c.next_decision_tick = c.next_decision_tick.max(wake);
                    continue;
                }
                // Walk back to the camp along the pavements.
                let here = c.pos;
                let k = slotmap::Key::data(&m).as_ffi();
                let jitter = Vec2::new(((k % 7) as f32 - 3.0) * 0.9, ((k / 7 % 5) as f32 - 2.0) * 0.9);
                // [r5-layered] Under a deck by way of the bay's edge, so the
                // walk ends on the ground and not on the deck overhead.
                if let Some(path) = self.ground_route(here, bed + jitter) {
                    let c = &mut self.citizens[m];
                    c.mode = crate::citizens::TravelMode::Walk;
                    c.activity = Activity::Traveling { to: None, purpose: Purpose::Wander, path, idx: 0 };
                    c.next_decision_tick = c.next_decision_tick.max(tick + 90);
                } else {
                    let c = &mut self.citizens[m];
                    c.pos = bed + jitter;
                    c.prev_pos = c.pos;
                    c.activity = Activity::Idle;
                }
            }
        }
    }

    // ── midnight ───────────────────────────────────────────────────────────

    pub(crate) fn daily_homeless(&mut self) {
        crate::prof_scope!("daily_homeless");
        let tick = self.clock.tick;
        let day = tick / crate::clock::MINUTES_PER_DAY;
        let list: Vec<(HouseholdId, u64)> = self.society.homeless.since.clone();
        for (hid, since) in list {
            let Some(hh) = self.households.get(hid) else { continue };
            if hh.home.is_some() {
                continue;
            }
            let members = hh.members.clone();
            let income: f32 = members.iter().filter_map(|m| self.citizens.get(*m)).map(|c| c.income).sum();
            // Outreach from a clinic or a police post that covers the camp.
            let bed = self.society.homeless.bed_of(hid);
            let reach = bed.map_or(0.0, |p| self.coverage_at(p, ServiceKind::Health).max(self.coverage_at(p, ServiceKind::Police)));
            if reach >= 0.5 && self.society_rng().random::<f32>() < OUTREACH_CHANCE {
                let home = self.buildings.iter().filter(|(_, b)| b.land_use == LandUse::Residential && b.operating() && b.free_homes() > 0 && b.rent <= income * OUTREACH_SHARE).min_by(|a, b| a.1.rent.total_cmp(&b.1.rent)).map(|(id, _)| id);
                if let Some(home) = home {
                    self.society_move_household(hid, home, "An outreach worker found us a place at {}.");
                    self.society.homeless.stats.outreach_total += 1;
                    continue;
                }
            }
            // Long enough on the street and some give up on the town.
            if day.saturating_sub(since / crate::clock::MINUTES_PER_DAY) >= GIVE_UP_DAYS && self.society_rng().random::<f32>() < GIVE_UP_CHANCE {
                for m in &members {
                    if let Some(c) = self.citizens.get_mut(*m) {
                        c.remember(tick, "Nothing for us here. Hitching out.");
                        self.concerns.heard(*m, c, crate::concerns::Concern::Housing, 0.8);
                    }
                }
                self.society.homeless.stats.left_town_total += members.len() as u32;
                self.society_emigrate_household(hid, crate::economy::LeaveReason::Homeless);
            }
        }
        let camps = self.society.homeless.camps.len() as u32;
        let people = self.homeless_people() as u32;
        let s = &mut self.society.homeless.stats;
        s.camps_history.push(camps);
        if s.camps_history.len() > 3 {
            s.camps_history.remove(0);
        }
        s.people_history.push(people);
        if s.people_history.len() > 3 {
            s.people_history.remove(0);
        }
        s.evicted_today = 0;
        s.notices_today = 0;
        s.rehoused_today = 0;
        s.meals_today = 0;
    }

    /// People living on the street (in camps, in vehicles or rough).
    pub fn homeless_people(&self) -> usize {
        self.society.homeless.since.iter().filter_map(|(h, _)| self.households.get(*h)).map(|h| h.members.len()).sum()
    }

    /// [feat/pt-ux] Order a camper or van at the kerb towed: the truck
    /// takes it within `RV_TOW_TICKS`. Who lives in it moves on to a camp.
    pub fn order_tow_rv(&mut self, seed: u64) -> Result<(), &'static str> {
        let now = self.clock.tick;
        let r = self.society.homeless.rvs.iter_mut().find(|r| r.seed == seed).ok_or("no such camper or van")?;
        if r.tow_at.is_some_and(|t| t <= now + RV_TOW_TICKS) {
            return Err("a tow truck is already coming for it");
        }
        r.tow_at = Some(now + RV_TOW_TICKS);
        let hid = r.household;
        if r.lived_in() {
            let members = self.households.get(hid).map(|h| h.members.clone()).unwrap_or_default();
            for m in members {
                if let Some(c) = self.citizens.get_mut(m) {
                    c.remember(now, "A notice on the windscreen: the van gets towed today. Where do we go now?");
                    c.mood = (c.mood - 0.1).max(0.0);
                }
            }
        }
        Ok(())
    }

    /// [feat/pt-ux] A lever for trying it out (the remote API's `society
    /// {action: abandon_rv}`): the household walks away from its van (to a
    /// camp) and the van stands abandoned until the contractor tows it.
    pub fn abandon_rv(&mut self, seed: u64) -> Result<(), &'static str> {
        let now = self.clock.tick;
        let r = self.society.homeless.rvs.iter_mut().find(|r| r.seed == seed).ok_or("no such camper or van")?;
        if !r.lived_in() {
            return Err("already abandoned");
        }
        r.abandoned = Some(now);
        r.tow_at = Some(now + RV_ABANDONED_DAYS * 1440);
        let hid = r.household;
        self.settle_homeless(hid);
        Ok(())
    }

    /// Campers and vans whose tow time came: gone. A household that lived
    /// in one is settled again (a camp, most likely).
    fn tow_due_rvs(&mut self, now: u64) {
        let due: Vec<(HouseholdId, bool)> = self.society.homeless.rvs.iter().filter(|r| r.tow_at.is_some_and(|t| t <= now)).map(|r| (r.household, r.lived_in())).collect();
        if due.is_empty() {
            return;
        }
        self.society.homeless.rvs.retain(|r| !r.tow_at.is_some_and(|t| t <= now));
        for (hid, lived) in due {
            if lived && self.households.get(hid).is_some_and(|h| h.home.is_none() && !h.members.is_empty()) {
                for m in self.households[hid].members.clone() {
                    if let Some(c) = self.citizens.get_mut(m) {
                        c.remember(now, "They towed the van with everything in it.");
                    }
                }
                self.settle_homeless(hid);
            }
        }
    }

    /// Is this citizen living on the street?
    pub fn is_homeless(&self, c: CitizenId) -> bool {
        self.citizens.get(c).and_then(|c| c.household).is_some_and(|h| self.society.homeless.since.iter().any(|s| s.0 == h))
    }

    pub(crate) fn splat_homeless(&self, b: &mut LandValueBuilder) {
        for c in &self.society.homeless.camps {
            b.splat(c.pos, CAMP_LV_RADIUS, -CAMP_LV * c.tents() as f32);
        }
        for r in self.society.homeless.rvs.iter().filter(|r| r.parked(self.clock.tick)) {
            b.splat(r.pos, 50.0, -CAMP_LV);
        }
    }
}

#[cfg(test)]
mod pitch_tests {
    use super::*;

    /// [K31] Camps on a street of vacant lots do not all sit square on
    /// their lots' centres: each pitches somewhere of its own on its lot.
    #[test]
    fn camps_pitch_off_centre_and_on_their_lot() {
        let mut w = World::new(crate::WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        w.implement();
        let mut off = 0;
        let mut n = 0;
        for (id, l) in w.lots.iter().filter(|(_, l)| l.usable() && l.area() > 150.0) {
            let along = (l.front_edge[1] - l.front_edge[0]).normalize_or_zero();
            let (p, dir) = camp_pitch(l, id, along);
            assert!(l.contains(p), "a pitch on its own lot");
            assert!((dir.length() - 1.0).abs() < 1e-3);
            n += 1;
            if p.distance(l.center) > 1.0 {
                off += 1;
            }
            assert_eq!(camp_pitch(l, id, along), (p, dir), "the same lot, the same pitch");
        }
        assert!(n > 5 && off * 2 > n, "{off} of {n} pitched off centre");
    }
}
