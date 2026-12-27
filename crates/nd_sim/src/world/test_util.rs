//! [rf-simworld] Fixtures the world's test files share. Each of these was
//! pasted into up to 28 `*_tests.rs` files; one copy now.
//! [r28-hygiene] (#34) `TestCity`, the one test-town builder, is also
//! `nd_sim::testkit::TestCity` for other crates' tests (feature `testkit`).
#![cfg_attr(not(test), allow(dead_code))]

use super::*;
use crate::mind::IdleMind;

/// [r28-hygiene] (#34) The test town every test builds its world from: the
/// default config with dead ends leading elsewhere (the old
/// `WorldConfig::test_town`), and what a test changes on top said by name.
/// `TestCity::flat().quiet().build()` is the usual one.
/// [r33-fixes] Puts `z` into a building for another crate's test fixture
/// (`Building::put_business` is crate-private; a standing building's trade
/// changes through `World::set_business`).
#[cfg(any(test, feature = "testkit"))]
pub fn fit_business(b: &mut Building, z: Option<crate::market::Business>) {
    b.put_business(z);
}

#[cfg(test)]
impl World {
    /// The roads a test laid within `r` of the middle, each with its line:
    /// not the highway and the railway the map came with, which are the
    /// plan's first gestures.
    pub(in crate::world) fn streets_within(&self, r: f32) -> Vec<(crate::plan::GestureId, Vec<Vec2>)> {
        let roads = self.master.gestures.iter().filter(|(_, g)| matches!(g, crate::plan::Gesture::Road { .. }));
        roads.map(|(id, g)| (*id, g.road_polyline())).filter(|(_, l)| l.iter().all(|p| p.length() < r)).collect()
    }
}

#[derive(Clone)]
pub struct TestCity {
    config: WorldConfig,
    treasury: Option<f32>,
}

impl TestCity {
    /// The test town on its generated landscape.
    pub fn new() -> Self {
        Self { config: WorldConfig { dead_ends_lead_elsewhere: true, ..WorldConfig::default() }, treasury: None }
    }

    /// The test town on flat ground with no water or highway.
    pub fn flat() -> Self {
        Self::new().with(|c| c.landscape = crate::landscape::LandscapeParams::flat())
    }

    /// No emergencies and no society (crime, events): roads, traffic and
    /// building alone.
    pub fn quiet(self) -> Self {
        self.with(|c| {
            c.emergencies = false;
            c.society = false;
        })
    }

    /// The treasury the town starts with.
    pub fn treasury(mut self, money: f32) -> Self {
        self.treasury = Some(money);
        self
    }

    /// Anything else in the config.
    pub fn with(mut self, f: impl FnOnce(&mut WorldConfig)) -> Self {
        f(&mut self.config);
        self
    }

    pub fn build(self) -> World {
        let mut w = World::new(self.config);
        if let Some(t) = self.treasury {
            w.economy.treasury = t;
        }
        w
    }
}

impl Default for TestCity {
    fn default() -> Self {
        Self::new()
    }
}

/// A square outline, corner (`x0`, `y0`), side `size`.
pub(super) fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
}

/// A rectangle outline, corner (`x0`, `y0`), `w` by `h`.
pub(super) fn rect(x0: f32, y0: f32, w: f32, h: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + w, y0), Vec2::new(x0 + w, y0 + h), Vec2::new(x0, y0 + h)]
}

/// The save text as the version before today's wrote it: its load runs the
/// repairs a save of today's version does not need (`loads_as_saved`).
pub(super) fn as_an_older_save(w: &World) -> String {
    let text = w.to_ron().unwrap();
    let now = format!("version: {SAVE_VERSION},");
    assert!(text.contains(&now));
    text.replacen(&now, &format!("version: {},", SAVE_VERSION - 1), 1)
}

/// `ticks` ticks with the idle mind.
pub(super) fn run(w: &mut World, ticks: usize) {
    let mut minds = IdleMind;
    for _ in 0..ticks {
        w.tick(&mut minds);
    }
}

/// `n` ticks with the idle mind.
pub(super) fn tick(w: &mut World, n: u32) {
    let mut minds = IdleMind;
    for _ in 0..n {
        w.tick(&mut minds);
    }
}

/// [r45-crowd] `n` more people, like the first in town.
pub(super) fn more_people(w: &mut World, n: usize) -> Vec<CitizenId> {
    let one = w.citizens.values().next().unwrap().clone();
    (0..n).map(|k| w.citizens.insert(Citizen { seed: 1 + k as u64, home: None, ..one.clone() })).collect()
}

/// Pairs of these riders and walkers closer than 0.4 m, where they are drawn.
pub(super) fn inside_each_other(w: &World, ids: &[CitizenId]) -> usize {
    let on_the_way = ids.iter().filter_map(|&id| w.citizens.get(id).filter(|c| c.activity.is_traveling()).map(|c| (id, c)));
    let aside = |id: CitizenId, c: &Citizen| if c.mode == TravelMode::Bike { crate::rider_pose::lane_offset(w, id, c.heading) } else { Vec2::ZERO };
    let at: Vec<(Vec2, f32)> = on_the_way.map(|(id, c)| (c.pos + aside(id, c), w.rider_level(c))).collect();
    (0..at.len()).map(|i| at[i + 1..].iter().filter(|b| at[i].0.distance(b.0) < 0.4 && (at[i].1 - b.1).abs() < 2.0).count()).sum()
}

/// Every building site finished at once.
pub(super) fn finish_all(w: &mut World) {
    let ids: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.construction.is_some()).map(|(id, _)| id).collect();
    for id in ids {
        w.finish_construction(id);
    }
}

/// The vacant usable lot of `lu` nearest `p`.
pub(super) fn lot_near(w: &World, p: Vec2, lu: LandUse) -> LotId {
    w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.land_use == lu).min_by(|a, b| a.1.center.distance(p).total_cmp(&b.1.center.distance(p))).map(|(id, _)| id).expect("a vacant lot")
}

/// A building put up on `lot` and finished.
pub(super) fn built(w: &mut World, lot: LotId) -> Option<BuildingId> {
    w.build_on(lot);
    let b = w.lots[lot].building?;
    w.finish_construction(b);
    Some(b)
}

/// A household of two with work-sized incomes in `home`.
pub(super) fn move_in(w: &mut World, home: BuildingId) -> HouseholdId {
    let at = w.building_entrance(home).unwrap();
    let hid = w.households.insert(Household { members: Vec::new(), home: Some(home), money: 500.0, groceries: 10.0, rent_stress_days: 0, moved_day: 0, notice: None });
    for k in 0..2 {
        let mut c = Citizen::newcomer(format!("Reyes {k}"), 40 + k, 40, Some(home), Some(hid), at, 0);
        c.income = 150.0;
        c.inside = Some(home);
        c.activity = Activity::AtHome;
        c.next_decision_tick = u64::MAX;
        let id = w.citizens.insert(c);
        w.households[hid].members.push(id);
        w.buildings[home].residents.push(id);
    }
    w.buildings[home].households.push(hid);
    hid
}

/// The first river's point nearest y = 0: where, its flow, the normal
/// towards the map's middle, and its width.
pub(super) fn river_spot(w: &World) -> (Vec2, Vec2, Vec2, f32) {
    let r = &w.landscape.rivers[0];
    let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
    let (seg, _, _) = r.nearest(p);
    let flow = r.flow(seg);
    let mut n = Vec2::new(-flow.y, flow.x);
    if n.dot(-p) < 0.0 {
        n = -n;
    }
    (p, flow, n, r.width)
}

/// [r42-bridges] An island world and two shores with `lo` to `hi` meters of sea between.
pub fn strait(lo: f32, hi: f32) -> (World, Vec2, Vec2) {
    for seed in 1..12 {
        let w = World::new(WorldConfig { landscape: LandscapeParams::preset(crate::landscape::LandscapePreset::Islands, seed), ..WorldConfig::default() });
        let land = &w.landscape;
        for k in 0..72 {
            let dir = Vec2::from_angle(k as f32 / 72.0 * std::f32::consts::TAU);
            let wet = |r: f32| land.is_water(dir * r);
            let mut from = None;
            for i in 20..160 {
                let r = i as f32 * 10.0;
                match (from, wet(r)) {
                    (None, true) => from = Some(r),
                    (Some(a), false) => {
                        let (p, q) = (dir * (a - 60.0), dir * (r + 60.0));
                        if (lo..hi).contains(&(r - a)) && !land.is_water(p) && !land.is_water(q) && w.roads.segments_in_box(p.min(q), p.max(q)).next().is_none() {
                            return (w, p, q);
                        }
                        from = None;
                    }
                    _ => {}
                }
            }
        }
    }
    panic!("no strait of {lo} to {hi} m");
}

/// [r47-cross] An avenue along x, and a street of `lanes` each way that leaves it at the origin
/// at `deg` degrees on a curve, in pieces as the road tool lays its tightest one (15 degrees
/// each): `turns` of them to the left (`way` 1) or the right (-1), then straight on.
pub fn curved_arm(lanes: u8, deg: f32, way: f32, turns: usize) -> crate::roads::RoadNetwork {
    let piece = [4.2f32, 6.3, 8.4][lanes as usize - 1];
    let mut line = vec![Vec2::ZERO];
    for k in 0..=turns {
        let d = Vec2::from_angle((deg + way * 15.0 * k as f32).to_radians());
        line.push(line[k] + d * if k == turns { 120.0 } else { piece });
    }
    let mut roads = crate::roads::RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-150.0, 0.0), Vec2::ZERO, Vec2::new(150.0, 0.0)], 2, 2);
    roads.add_polyline(&line, lanes, lanes);
    roads
}
