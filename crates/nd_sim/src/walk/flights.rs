//! The straight flights of the footbridges' stairs, for whoever walks along
//! the sidewalk beside one.

use super::*;

/// [r19-polish] (PH5) The straight flights of the footbridges' stairs,
/// binned by `FLIGHT_BIN` meter cell: a walker at grade whose way runs
/// along the sidewalk under a flight's low end (the walk graph's sidewalk
/// line passes where the stairs stand) is drawn beside the flight, not
/// through its steps with only the head showing.
#[derive(Default)]
pub struct StairFlights {
    bins: HashMap<(i32, i32), Vec<Flight>>,
}

#[derive(Clone, Copy)]
struct Flight {
    /// Where the flight leaves the deck's edge, on its center line.
    a: Vec2,
    along: Vec2,
    run: f32,
    half: f32,
    /// The deck's height over the foot.
    rise: f32,
}

const FLIGHT_BIN: f32 = 32.0;

impl StairFlights {
    /// The flights of `walk`'s footbridges.
    pub fn of(walk: &WalkGraph) -> Self {
        let mut bins: HashMap<(i32, i32), Vec<Flight>> = HashMap::new();
        for fb in &walk.footbridges {
            for i in 0..2 {
                let st = &fb.stairs[i];
                if st.kind != StairKind::Straight {
                    continue;
                }
                let (top, foot) = (fb.top[i], fb.foot[i]);
                let run = top.distance(foot);
                if run < 1.0 || fb.level <= 0.5 {
                    continue;
                }
                let along = (foot - top) / run;
                let head = STRAIGHT_HEAD.min(run * 0.5);
                let fl = Flight { a: top + along * head, along, run: run - head, half: fb.width * 0.5, rise: fb.level };
                let reach = Vec2::splat(fb.width);
                let (lo, hi) = (fl.a.min(foot) - reach, fl.a.max(foot) + reach);
                let b = |v: f32| (v / FLIGHT_BIN).floor() as i32;
                for y in b(lo.y)..=b(hi.y) {
                    for x in b(lo.x)..=b(hi.x) {
                        bins.entry((x, y)).or_default().push(fl);
                    }
                }
            }
        }
        Self { bins }
    }

    pub fn is_empty(&self) -> bool {
        self.bins.is_empty()
    }

    /// `p` moved out to the side of any flight whose steps it stands in
    /// (where they are too low to walk under).
    pub fn nudge(&self, p: Vec2) -> Vec2 {
        let Some(fls) = self.bins.get(&((p.x / FLIGHT_BIN).floor() as i32, (p.y / FLIGHT_BIN).floor() as i32)) else { return p };
        let mut p = p;
        for fl in fls {
            let rel = p - fl.a;
            let s = rel.dot(fl.along);
            if s < 0.0 || s > fl.run {
                continue;
            }
            let side = fl.along.perp();
            let x = rel.dot(side);
            let clear = fl.half + 0.3;
            if x.abs() >= clear {
                continue;
            }
            // The flight's top over the sidewalk here: under 2.4 m a
            // walker's head is in the steps; under 0.2 m they are at the
            // foot, where they step onto it.
            let h = fl.rise * (1.0 - s / fl.run);
            if !(0.2..2.4).contains(&h) {
                continue;
            }
            let sign = if x >= 0.0 { 1.0 } else { -1.0 };
            p += side * (sign * (clear + 0.05) - x);
        }
        p
    }
}
