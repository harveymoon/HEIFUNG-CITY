//! [r34-offroad] The military base (Harvey 2026-12-01: "millitary base, for
//! now we wont have any control about what is inside but we can 'upgrade'
//! this base and it expands its size like other large facilities. also
//! needs the trucks and vheicles, the chinooks can park there"; 2026-12-09:
//! it employs some townspeople, pays the city a fee, lowers land value
//! nearby through noise, and has occasional events: convoys, exercises,
//! Chinook flyovers).
//!
//! The data: the base's step, its footprint (a rectangle whose gate side
//! stays on its street while each step grows it back and sideways), what
//! stands inside at real-world scale ([`Base::layout`]), the fleet, the
//! events and the books. The systems are in `world/military.rs`. Fictional
//! and story-neutral: no real forces, no insignia.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// The base's steps: (name, width along its street, depth back from it, in
/// metres). A small garrison is a few hundred metres across; a major base
/// with an airfield is kilometres, so the last step stops at a size a city
/// map can hold.
pub const STEPS: [(&str, f32, f32); 4] = [("Outpost", 240.0, 170.0), ("Garrison", 340.0, 240.0), ("Base", 460.0, 310.0), ("Major base", 600.0, 400.0)];
/// Townspeople it employs at each step (cooks, clerks, mechanics, guards,
/// cleaners: civilian staff; the soldiers come from away).
pub const JOBS: [u16; 4] = [60, 150, 280, 450];
/// What it pays the city a day at each step (a host-community fee in lieu
/// of rates: the ground is the forces', not taxed; on the ledger's
/// property tax line, itemised under the base).
pub const FEE_PER_DAY: [f32; 4] = [500.0, 1_200.0, 2_400.0, 4_000.0];
/// The city's share of putting it down (its access road, mains and the
/// land) and of each step up.
pub const PLACE_COST: f32 = 40_000.0;
pub const UPGRADE_COST: [f32; 3] = [60_000.0, 120_000.0, 200_000.0];
/// Its noise on the land round it (`LandValueBuilder::splat_nuisance`):
/// reach `NOISE_REACH + NOISE_REACH_STEP * step` metres, weight
/// `NOISE_WEIGHT + NOISE_WEIGHT_STEP * step` (homes feel it most): a
/// firing range, the motor pool, rotors. An outpost: 350 m, 0.061; a major
/// base: 620 m, 0.109.
pub const NOISE_REACH: f32 = 260.0;
pub const NOISE_REACH_STEP: f32 = 90.0;
pub const NOISE_WEIGHT: f32 = 0.045;
pub const NOISE_WEIGHT_STEP: f32 = 0.016;
/// Vehicles in its motor pool at each step (lorries and utility 4x4s).
pub const FLEET: [u8; 4] = [6, 12, 20, 30];
/// Chinooks based there (one a helipad).
pub const CHINOOKS: [u8; 4] = [1, 2, 3, 4];
/// The most the ground under it may be levelled by (m).
pub const MAX_EARTHWORK: f32 = 14.0;

/// What the base is doing today beyond its routine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    #[default]
    Routine,
    /// A convoy of lorries out through town to the map edge in the morning,
    /// back in the afternoon.
    Convoy,
    /// An exercise: the motor pool out and about all day, a Chinook up.
    Exercise,
    /// A Chinook flies a loop over the city and back.
    Flyover,
}

impl EventKind {
    pub const ALL: [EventKind; 4] = [EventKind::Routine, EventKind::Convoy, EventKind::Exercise, EventKind::Flyover];

    pub fn key(self) -> &'static str {
        match self {
            EventKind::Routine => "routine",
            EventKind::Convoy => "convoy",
            EventKind::Exercise => "exercise",
            EventKind::Flyover => "flyover",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EventKind::Routine => "Routine day",
            EventKind::Convoy => "Convoy through town",
            EventKind::Exercise => "Exercise",
            EventKind::Flyover => "Chinook flyover",
        }
    }

    pub fn parse(s: &str) -> Option<EventKind> {
        Self::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s.trim()))
    }
}

/// A Chinook's flight from the base and back: up from pad `pad`, round
/// `waypoints` at cruise height, down on the pad again.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flight {
    pub pad: u8,
    pub started: u64,
    pub waypoints: Vec<Vec2>,
}

/// Ticks a flyover takes (up, round, down), a minute a tick.
pub const FLIGHT_TICKS: u64 = 24;
/// Its cruise height over the town (m).
pub const FLIGHT_CRUISE: f32 = 90.0;

impl Flight {
    pub fn end_tick(&self) -> u64 {
        self.started + FLIGHT_TICKS
    }

    /// Where the helicopter is at `tick` plus `frac`: (position, height
    /// above the pad, heading, done), flying from `pad` round the
    /// waypoints and back.
    pub fn pose(&self, pad: Vec2, tick: u64, frac: f32) -> (Vec2, f32, f32, bool) {
        let t = (tick.saturating_sub(self.started) as f32 + frac.clamp(0.0, 1.0)) / FLIGHT_TICKS as f32;
        if t >= 1.0 {
            return (pad, 0.0, 0.0, true);
        }
        let mut pts = vec![pad];
        pts.extend(self.waypoints.iter().copied());
        pts.push(pad);
        let lens: Vec<f32> = pts.windows(2).map(|w| w[0].distance(w[1]).max(1e-3)).collect();
        let total: f32 = lens.iter().sum();
        // Up over the first eighth, down over the last.
        let ease = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let h = FLIGHT_CRUISE * ease(t / 0.12).min(ease((1.0 - t) / 0.12));
        // Moving only once up, and down only once over the pad.
        let along = ((t - 0.06) / 0.88).clamp(0.0, 1.0);
        let mut s = total * along;
        for (k, &l) in lens.iter().enumerate() {
            if s <= l || k + 1 == lens.len() {
                let (a, b) = (pts[k], pts[k + 1]);
                let d = b - a;
                return (a + d * (s / l).clamp(0.0, 1.0), h, d.y.atan2(d.x), false);
            }
            s -= l;
        }
        (pad, 0.0, 0.0, true)
    }
}

/// One part of the base as drawn: its kind, centre and size in the base's
/// own frame (x along the street, y back from the gate), and storeys.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Part {
    pub kind: PartKind,
    pub at: Vec2,
    pub size: Vec2,
    /// Storeys (0 for open ground: an apron, a pad, a yard).
    pub floors: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum PartKind {
    /// The guarded gate: a guardhouse, a barrier, a chicane of blocks.
    Gate,
    /// The headquarters and offices.
    Offices,
    /// Barracks blocks.
    Barracks,
    /// The mess hall and gym.
    Mess,
    /// The motor pool: a hardstanding with the lorries and 4x4s in rows.
    MotorPool,
    /// The motor pool's workshop sheds.
    Workshop,
    /// An aircraft hangar (curved roof).
    Hangar,
    /// A helipad on the apron: one a Chinook.
    Helipad,
    /// The parade ground.
    Parade,
    /// Fuel tanks behind a bund.
    Fuel,
    /// A watchtower on the fence.
    Tower,
}

impl PartKind {
    pub fn key(self) -> &'static str {
        match self {
            PartKind::Gate => "gate",
            PartKind::Offices => "offices",
            PartKind::Barracks => "barracks",
            PartKind::Mess => "mess",
            PartKind::MotorPool => "motor_pool",
            PartKind::Workshop => "workshop",
            PartKind::Hangar => "hangar",
            PartKind::Helipad => "helipad",
            PartKind::Parade => "parade",
            PartKind::Fuel => "fuel",
            PartKind::Tower => "tower",
        }
    }
}

/// The city's military base.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Base {
    pub name: String,
    /// The middle of its gate side, at the edge of its street's corridor.
    pub front: Vec2,
    /// Along the street (unit); the base lies on its left ([`Base::back`]).
    pub along: Vec2,
    /// 1..=4 ([`STEPS`]).
    pub step: u8,
    /// The building that stands for it (its lot is the whole footprint).
    pub building: Option<crate::buildings::BuildingId>,
    #[serde(default)]
    pub lot: Option<crate::zoning::LotId>,
    pub placed_day: u64,
    /// Today's event (`Routine` most days), and the day it was drawn.
    #[serde(default)]
    pub event: EventKind,
    #[serde(default)]
    pub event_day: u64,
    /// The motor pool's vehicles on the road now.
    #[serde(default)]
    pub out: Vec<crate::traffic::CarId>,
    /// Convoy lorries due back from the map edge: (how many, minute of
    /// the day).
    #[serde(default)]
    pub convoy_back: Option<(u8, u32)>,
    /// Chinooks up on a flyover or an exercise sortie.
    #[serde(default)]
    pub flights: Vec<Flight>,
    /// Books: the fee paid the city today and in all, the motor pool's runs,
    /// convoys, flyovers and exercises so far.
    #[serde(default)]
    pub fee_today: f32,
    #[serde(default)]
    pub fee_total: f32,
    #[serde(default)]
    pub runs_today: u32,
    #[serde(default)]
    pub runs_total: u32,
    #[serde(default)]
    pub convoys_total: u32,
    #[serde(default)]
    pub flyovers_total: u32,
    #[serde(default)]
    pub exercises_total: u32,
}

impl Base {
    pub fn new(name: String, front: Vec2, along: Vec2, day: u64) -> Self {
        Base {
            name,
            front,
            along: along.normalize_or(Vec2::X),
            step: 1,
            building: None,
            lot: None,
            placed_day: day,
            event: EventKind::Routine,
            event_day: 0,
            out: Vec::new(),
            convoy_back: None,
            flights: Vec::new(),
            fee_today: 0.0,
            fee_total: 0.0,
            runs_today: 0,
            runs_total: 0,
            convoys_total: 0,
            flyovers_total: 0,
            exercises_total: 0,
        }
    }

    fn idx(&self) -> usize {
        (self.step.clamp(1, 4) - 1) as usize
    }

    pub fn step_name(&self) -> &'static str {
        STEPS[self.idx()].0
    }

    /// Width along the street and depth back from it, at its step.
    pub fn size(&self) -> (f32, f32) {
        let (_, w, d) = STEPS[self.idx()];
        (w, d)
    }

    pub fn jobs(&self) -> u16 {
        JOBS[self.idx()]
    }

    pub fn fee_per_day(&self) -> f32 {
        FEE_PER_DAY[self.idx()]
    }

    pub fn fleet(&self) -> u8 {
        FLEET[self.idx()]
    }

    pub fn chinooks(&self) -> u8 {
        CHINOOKS[self.idx()]
    }

    /// What the next step up costs the city (None at the top).
    pub fn upgrade_cost(&self) -> Option<f32> {
        (self.step < 4).then(|| UPGRADE_COST[self.idx()])
    }

    /// Its noise: (reach m, weight).
    pub fn noise(&self) -> (f32, f32) {
        let s = self.step as f32;
        (NOISE_REACH + NOISE_REACH_STEP * s, NOISE_WEIGHT + NOISE_WEIGHT_STEP * s)
    }

    /// Away from the street, into the base (unit).
    pub fn back(&self) -> Vec2 {
        Vec2::new(-self.along.y, self.along.x)
    }

    /// A point of the base's frame in the world.
    pub fn world(&self, p: Vec2) -> Vec2 {
        self.front + self.along * p.x + self.back() * p.y
    }

    /// A world point in the base's frame.
    pub fn local(&self, p: Vec2) -> Vec2 {
        let d = p - self.front;
        Vec2::new(d.dot(self.along), d.dot(self.back()))
    }

    /// Its footprint at step `step`, counter-clockwise.
    pub fn corners_at(&self, step: u8) -> [Vec2; 4] {
        let (_, w, d) = STEPS[(step.clamp(1, 4) - 1) as usize];
        let c = [Vec2::new(-w * 0.5, 0.0), Vec2::new(w * 0.5, 0.0), Vec2::new(w * 0.5, d), Vec2::new(-w * 0.5, d)];
        let mut out = c.map(|p| self.world(p));
        if crate::geom::polygon_area(&out) < 0.0 {
            out.reverse();
        }
        out
    }

    pub fn corners(&self) -> [Vec2; 4] {
        self.corners_at(self.step)
    }

    pub fn footprint(&self) -> Vec<Vec2> {
        self.corners().to_vec()
    }

    pub fn center(&self) -> Vec2 {
        let (_, d) = self.size();
        self.world(Vec2::new(0.0, d * 0.5))
    }

    /// The gate, on the street side.
    pub fn gate(&self) -> Vec2 {
        self.world(Vec2::new(0.0, 6.0))
    }

    /// What stands inside at its step, in its own frame (x along the
    /// street, y back from the gate). Real-world sizes: a barracks block
    /// 64 x 14 m of three storeys, a hangar 44 x 34 m, a helipad 30 m
    /// square (a Chinook's rotors span 30 m tip to tip), the motor pool a
    /// hardstanding with bays 4.5 x 14 m.
    pub fn layout(&self) -> Vec<Part> {
        let (w, d) = self.size();
        let s = self.step as usize;
        let mut v = Vec::new();
        let p = |kind, x: f32, y: f32, sx: f32, sy: f32, floors: u8| Part { kind, at: Vec2::new(x, y), size: Vec2::new(sx, sy), floors };
        // The gate and the offices behind it, the parade ground behind those.
        v.push(p(PartKind::Gate, 0.0, 10.0, 18.0, 12.0, 1));
        v.push(p(PartKind::Offices, 0.0, 44.0, 46.0, 20.0, 2 + u8::from(s >= 3)));
        v.push(p(PartKind::Parade, 0.0, 90.0, 70.0, 40.0, 0));
        // The motor pool on the left of the gate, its workshop behind it.
        let mp_w = (60.0 + 25.0 * s as f32).min(w * 0.36);
        let mp_x = -w * 0.5 + 14.0 + mp_w * 0.5;
        v.push(p(PartKind::MotorPool, mp_x, 52.0, mp_w, 60.0, 0));
        v.push(p(PartKind::Workshop, mp_x, 98.0, mp_w.min(70.0), 18.0, 1));
        // Barracks in rows on the right of the gate.
        let rows = s.min(4);
        for r in 0..rows {
            for c in 0..(1 + s / 2) {
                let x = 82.0 + 72.0 * c as f32;
                if x + 32.0 > w * 0.5 - 12.0 || 34.0 + 30.0 * r as f32 > d - 90.0 {
                    continue;
                }
                v.push(p(PartKind::Barracks, x, 34.0 + 30.0 * r as f32, 64.0, 14.0, 3));
            }
        }
        v.push(p(PartKind::Mess, 82.0, (34.0 + 30.0 * rows as f32 + 6.0).min(d - 95.0), 40.0, 24.0, 1));
        // The helipad apron along the back, a hangar for each pair of pads.
        let pads = self.chinooks() as usize;
        for k in 0..pads {
            v.push(p(PartKind::Helipad, w * 0.5 - 30.0 - 44.0 * k as f32, d - 32.0, 30.0, 30.0, 0));
        }
        for k in 0..pads.div_ceil(2) {
            v.push(p(PartKind::Hangar, -w * 0.5 + 40.0 + 56.0 * k as f32, d - 36.0, 44.0, 34.0, 1));
        }
        // Fuel tanks behind a bund towards the back.
        v.push(p(PartKind::Fuel, -w * 0.5 + 30.0, d - 90.0, 30.0, 22.0, 1));
        // Watchtowers at the corners of the fence.
        for (x, y) in [(-w * 0.5 + 4.0, 4.0), (w * 0.5 - 4.0, 4.0), (-w * 0.5 + 4.0, d - 4.0), (w * 0.5 - 4.0, d - 4.0)] {
            v.push(p(PartKind::Tower, x, y, 4.0, 4.0, 3));
        }
        v
    }

    /// The helipads' centres in the world, in pad order.
    pub fn pads(&self) -> Vec<Vec2> {
        self.layout().iter().filter(|p| p.kind == PartKind::Helipad).map(|p| self.world(p.at)).collect()
    }

    /// The motor pool's parking bays in the world: (centre, heading) for
    /// each of the fleet's vehicles, rows of 4.5 x 14 m bays nose to the
    /// back of the base.
    pub fn bays(&self) -> Vec<(Vec2, f32)> {
        let Some(mp) = self.layout().into_iter().find(|p| p.kind == PartKind::MotorPool) else { return Vec::new() };
        let cols = ((mp.size.x - 6.0) / 4.5).floor().max(1.0) as usize;
        let heading = self.back().y.atan2(self.back().x);
        (0..self.fleet() as usize)
            .map(|i| {
                let (r, c) = (i / cols, i % cols);
                let x = mp.at.x - mp.size.x * 0.5 + 5.0 + 4.5 * c as f32;
                let y = mp.at.y - mp.size.y * 0.5 + 8.0 + 14.0 * r as f32;
                (self.world(Vec2::new(x, y)), heading)
            })
            .collect()
    }
}

/// Does the motor pool's bay `i` (`Base::bays`) hold a lorry (else a
/// utility 4x4)? Two lorries to a 4x4.
pub fn bay_holds_lorry(i: usize) -> bool {
    i % 3 != 2
}

/// The city's military base, if one is placed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Military {
    #[serde(default)]
    pub base: Option<Base>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_grows_back_and_sideways_from_its_gate() {
        let mut b = Base::new("Camp Halvard".into(), Vec2::new(100.0, 0.0), Vec2::X, 0);
        let mut last = 0.0;
        for step in 1..=4u8 {
            b.step = step;
            let fp = b.footprint();
            let a = crate::geom::polygon_area(&fp).abs();
            assert!(a > last * 1.3, "step {step} grows: {a}");
            last = a;
            // The gate side stays on the street: two corners on y = 0.
            assert_eq!(fp.iter().filter(|c| c.y.abs() < 1e-3).count(), 2);
            assert!(crate::geom::point_in_polygon(b.gate(), &fp) && crate::geom::point_in_polygon(b.center(), &fp));
            assert_eq!(b.pads().len(), b.chinooks() as usize);
            assert_eq!(b.bays().len(), b.fleet() as usize);
            for part in b.layout() {
                assert!(crate::geom::point_in_polygon(b.world(part.at), &fp), "{:?} at step {step} lies inside", part.kind);
            }
            for (bay, _) in b.bays() {
                assert!(crate::geom::point_in_polygon(bay, &fp), "a motor pool bay at step {step} lies inside");
            }
        }
        assert!(b.upgrade_cost().is_none());
    }

    #[test]
    fn a_flyover_leaves_its_pad_and_comes_back() {
        let f = Flight { pad: 0, started: 100, waypoints: vec![Vec2::new(500.0, 0.0), Vec2::new(500.0, 500.0)] };
        let pad = Vec2::ZERO;
        let (p0, h0, _, d0) = f.pose(pad, 100, 0.0);
        assert!(p0.distance(pad) < 1.0 && h0 < 1.0 && !d0);
        let (_, hm, _, _) = f.pose(pad, 112, 0.0);
        assert!(hm > FLIGHT_CRUISE * 0.9);
        let (p1, h1, _, d1) = f.pose(pad, f.end_tick(), 0.0);
        assert!(p1 == pad && h1 == 0.0 && d1);
    }
}
