//! A boat's hull: a skin lofted between the waterline and the sheer, with a
//! flare to its sides and a rake to its ends, painted in bands that follow
//! the water or the deck.

use super::sheet::{sheet, Grain, Rgb};
use crate::color::mix;
use crate::hash::hash2;
use crate::mesh::MeshData;
use glam::Vec3;

/// How a hull closes at one end.
#[derive(Clone, Copy, Debug)]
pub(super) struct End {
    /// How far the sides run straight before they close: 2 a leaf, 6 a box.
    pub full: f32,
    /// How they close: 1 to an edge, 0.5 in an arc.
    pub round: f32,
    /// The width left at the end itself, of the beam: a transom, a ramp.
    pub square: f32,
    /// How far the deck runs out over the waterline, m.
    pub rake: f32,
    /// How much higher the deck is there, m.
    pub rise: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hull {
    pub len: f32,
    pub beam: f32,
    pub draft: f32,
    /// The deck over the water where it is lowest.
    pub deck: f32,
    /// The beam at the waterline, of the deck's.
    pub waist: f32,
    pub bow: End,
    pub stern: End,
}

/// A height on the skin.
#[derive(Clone, Copy, Debug)]
pub(super) enum At {
    /// Over the water, m.
    Water(f32),
    /// Over the deck's edge there, m.
    Deck(f32),
}

/// What the water and the years left on the paint.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wear {
    /// 0 fresh from the yard, 1 overdue.
    pub grime: f32,
    /// What runs down from the deck: rust on steel, soot and damp on wood.
    pub streak: Rgb,
    pub seed: u64,
}

const WEED: Rgb = [0.030, 0.042, 0.018];

impl Hull {
    fn end(&self, t: f32) -> &End {
        if t >= 0.0 { &self.bow } else { &self.stern }
    }

    fn t_of(&self, x: f32) -> f32 {
        (x / (self.len * 0.5)).clamp(-1.0, 1.0)
    }

    /// The deck's height at its edge at `x`.
    pub fn sheer(&self, x: f32) -> f32 {
        let t = self.t_of(x);
        self.deck + self.end(t).rise * t.abs().powf(2.2)
    }

    /// Half the width of the deck at `x`.
    pub fn half(&self, x: f32) -> f32 {
        self.plan(self.t_of(x), 1.0) * self.beam * 0.5
    }

    /// The plan's half-width (0..1) at `t`, `h` of the way from the water to
    /// the deck: finer at the water than on deck.
    fn plan(&self, t: f32, h: f32) -> f32 {
        let e = self.end(t);
        let (full, round) = (e.full * (0.72 + 0.28 * h), 1.0 + (e.round - 1.0) * (0.25 + 0.75 * h));
        e.square + (1.0 - e.square) * (1.0 - t.abs().powf(full)).max(0.0).powf(round)
    }

    /// A point of the skin, `t` from the stern (-1) to the bow (1), `y` over
    /// the water, on `side` (+1 starboard).
    pub fn skin(&self, t: f32, y: f32, side: f32) -> Vec3 {
        let e = self.end(t);
        let top = self.sheer(t * self.len * 0.5);
        let h = (y / top).clamp(0.0, 1.0);
        let under = (-y / self.draft).clamp(0.0, 1.0);
        let reach = self.len * 0.5 - e.rake * ((1.0 - h).powf(1.3) + 0.5 * under * under);
        let wide = (self.waist + (1.0 - self.waist) * h.powf(1.4)) * (1.0 - 0.62 * under * under * under);
        Vec3::new(t * reach, y, side * self.plan(t, h) * wide * self.beam * 0.5)
    }

    /// Stations from stern to bow, closer together toward the ends.
    pub fn stations(n: usize) -> Vec<f32> {
        (0..=n).map(|k| (std::f32::consts::FRAC_PI_2 * (2.0 * k as f32 / n as f32 - 1.0)).sin()).collect()
    }

    fn height(&self, t: f32, at: At) -> f32 {
        match at {
            At::Water(y) => y,
            At::Deck(y) => self.sheer(t * self.len * 0.5) + y,
        }
    }

    /// The skin, painted: rows from the keel up, each with its color; a row
    /// twice is a clean edge. Weed at the water, streaks down from the deck.
    pub fn clad(&self, m: &mut MeshData, n: usize, paint: &[(At, Rgb)], grain: Grain, wear: Wear) {
        let ts = Self::stations(n);
        for side in [1.0f32, -1.0] {
            let rows: Vec<Vec<Vec3>> = paint.iter().map(|(at, _)| ts.iter().map(|t| self.skin(*t, self.height(*t, *at), side)).collect()).collect();
            sheet(m, &rows, grain, |_| Vec3::Z * side, |p, r, c| self.worn(paint[r].1, p, ts[c], side, wear));
        }
        // A square end is a face of its own.
        for (t, e) in [(1.0f32, &self.bow), (-1.0, &self.stern)] {
            if e.square > 0.02 {
                let rows: Vec<Vec<Vec3>> = paint.iter().map(|(at, _)| [-1.0f32, -0.5, 0.0, 0.5, 1.0].iter().map(|s| { let y = self.height(t, *at); let p = self.skin(t, y, 1.0); Vec3::new(p.x, y, p.z * s) }).collect()).collect();
                sheet(m, &rows, grain, |_| Vec3::X * t, |p, r, _| self.worn(paint[r].1, p, t, 1.0, wear));
            }
        }
    }

    fn worn(&self, c: Rgb, p: Vec3, t: f32, side: f32, wear: Wear) -> Rgb {
        if p.y < -0.12 {
            return mix(c, WEED, 0.5);
        }
        let noise = |x: f32, salt: u64| {
            let (i, f) = (x.floor(), x - x.floor());
            let at = |k: f32| (hash2(wear.seed ^ salt, (k as i64 as u64) ^ if side > 0.0 { 0 } else { 0x5bd1 }) % 1000) as f32 / 1000.0;
            at(i) + (at(i + 1.0) - at(i)) * f * f * (3.0 - 2.0 * f)
        };
        let top = self.sheer(t * self.len * 0.5);
        // The weed's upper edge wanders with the boat's own trim.
        let fringe = 0.05 + 0.16 * noise(p.x * 0.7, 1) + 0.08 * noise(p.x * 2.9, 2);
        let weed = (1.0 - (p.y - fringe) / 0.12).clamp(0.0, 1.0) * (0.55 + 0.45 * wear.grime);
        let run = ((noise(p.x * 1.7, 3) - 0.52) * 3.2).clamp(0.0, 1.0) * (0.35 + 0.65 * (p.y / top).clamp(0.0, 1.0));
        let c = mix(c, wear.streak, run * 0.45 * wear.grime);
        // Salt and dust: paler and grayer here, darker there.
        let k = 0.90 + 0.20 * noise(p.x * 0.45 + p.y, 4);
        mix(c.map(|v| v * k), WEED, weed)
    }

    /// The deck's outline as a line (`sheet::outward`), `inset` in from the
    /// edge and `y` over it, between `x0` and `x1` on each side; all the way
    /// around when they reach both ends.
    pub fn rim(&self, n: usize, inset: f32, y: f32) -> Vec<Vec3> {
        let ts = Self::stations(n);
        let p = |t: f32, s: f32| {
            let x = t * self.len * 0.5;
            Vec3::new(x, self.sheer(x) + y, self.half(x) * s)
        };
        let mut line: Vec<Vec3> = ts.iter().map(|t| p(*t, 1.0)).chain(ts.iter().rev().map(|t| p(*t, -1.0))).collect();
        line.dedup_by(|a, b| a.distance_squared(*b) < 1e-6);
        if line[0].distance_squared(line[line.len() - 1]) > 1e-6 {
            line.push(line[0]);
        }
        super::sheet::moved(&line, -inset, 0.0)
    }

    /// One side of it from `x0` to `x1`, in a line's order.
    pub fn side(&self, side: f32, x0: f32, x1: f32, inset: f32, y: f32, step: f32) -> Vec<Vec3> {
        let n = ((x1 - x0) / step).ceil().max(1.0) as usize;
        let line: Vec<Vec3> = (0..=n)
            .map(|k| {
                let x = x0 + (x1 - x0) * k as f32 / n as f32;
                Vec3::new(x, self.sheer(x) + y, self.half(x) * side)
            })
            .collect();
        let line = if side > 0.0 { line } else { line.into_iter().rev().collect() };
        super::sheet::moved(&line, -inset, 0.0)
    }

    /// The deck's edge around one end (`+1` the bow) from `x0` on the one
    /// side to `x0` on the other, in a line's order.
    pub fn end_line(&self, end: f32, x0: f32, inset: f32, y: f32, n: usize) -> Vec<Vec3> {
        let half = self.len * 0.5;
        let xs: Vec<f32> = (0..=n).map(|k| x0 + (half - x0) * (k as f32 / n as f32 * std::f32::consts::FRAC_PI_2).sin()).collect();
        let p = |x: f32, s: f32| Vec3::new(x * end, self.sheer(x * end) + y, self.half(x * end) * s * end);
        let mut line: Vec<Vec3> = xs.iter().map(|x| p(*x, 1.0)).chain(xs.iter().rev().map(|x| p(*x, -1.0))).collect();
        line.dedup_by(|a, b| a.distance_squared(*b) < 1e-6);
        super::sheet::moved(&line, -inset, 0.0)
    }

    /// The deck between `x0` and `x1`, `inset` in from its edge, with a
    /// camber.
    #[allow(clippy::too_many_arguments)]
    pub fn floor(&self, m: &mut MeshData, x0: f32, x1: f32, inset: f32, y: f32, camber: f32, color: Rgb) {
        let n = ((x1 - x0) / 1.2).ceil().max(1.0) as usize;
        let edge = |s: f32| -> Vec<Vec3> {
            (0..=n)
                .map(|k| {
                    let x = x0 + (x1 - x0) * k as f32 / n as f32;
                    Vec3::new(x, self.sheer(x) + y, (self.half(x) - inset).max(0.0) * s)
                })
                .collect()
        };
        super::sheet::span(m, &edge(1.0), &edge(-1.0), 4, camber, Vec3::Y, color);
    }
}
