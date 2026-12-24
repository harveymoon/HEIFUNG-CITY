//! [r45-crowd] When people who sit out on a beach or in a park pack up: the one
//! rule for rain, for the last light and for a park's closing time. Each goes
//! at a moment of their own after what sends them home began (`Cue`), most of
//! them soon, never all at once; and when the rain has passed they come back
//! little by little (`Rain`). Who they are and where they go is
//! `world/time_to_go.rs`.

use serde::{Deserialize, Serialize};

/// What sends people home, the most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Cue {
    /// A storm, or rain as hard as one.
    Storm,
    Rain,
    /// Light rain: a few stay, under their umbrellas.
    Drizzle,
    /// The last light on a beach.
    Dusk,
    /// The park shuts.
    Closing,
}

impl Cue {
    /// When the first and the last of them go, minutes after it began, and
    /// the share who stay all the same.
    const fn times(self) -> (f32, f32, f32) {
        match self {
            Cue::Storm => (1.0, 11.0, 0.0),
            Cue::Rain => (2.0, 19.0, 0.0),
            Cue::Drizzle => (4.0, 20.0, 0.12),
            Cue::Dusk => (0.0, 30.0, 0.0),
            Cue::Closing => (0.0, 20.0, 0.0),
        }
    }

    /// Minutes until the last who go have gone.
    pub const fn last(self) -> u64 {
        self.times().1 as u64
    }

    /// Whether someone has gone `minutes` after it began who is `h` (0..1) of
    /// the way from the first of them to the last.
    pub fn gone(self, minutes: u64, h: f32) -> bool {
        let (first, last, stay) = self.times();
        let h = h / (1.0 - stay);
        h < 1.0 && minutes as f32 >= first + (last - first) * h
    }

    /// The share of them still there then.
    pub fn still_there(self, minutes: u64) -> f32 {
        let (first, last, stay) = self.times();
        stay + (1.0 - stay) * (1.0 - ((minutes as f32 - first) / (last - first)).clamp(0.0, 1.0))
    }

    pub fn wet(self) -> bool {
        matches!(self, Cue::Storm | Cue::Rain | Cue::Drizzle)
    }
}

/// Of those the rain keeps in, the share who still stay in five minutes after
/// it stops, and after every five minutes more: half are back in 40 minutes.
const STAY_IN: f32 = 0.92;

/// The rain (or snow) as those outdoors take it: saved with the weather,
/// kept up to date every tick (`Weather::watch_the_rain`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rain {
    /// How hard it has fallen since it came on, at the most; None: it is dry.
    pub cue: Option<Cue>,
    /// The tick it came on, or stopped.
    pub since: u64,
    /// The share of those out on a dry day who were out then.
    pub out: f32,
}

impl Default for Rain {
    fn default() -> Self {
        Rain { cue: None, since: 0, out: 1.0 }
    }
}

impl Rain {
    /// It falls as `now` this tick (None: not at all).
    pub fn note(&mut self, now: Option<Cue>, tick: u64) {
        match (self.cue, now) {
            (Some(c), Some(n)) => self.cue = Some(c.min(n)),
            (None, None) => {}
            _ => *self = Rain { cue: now, since: tick, out: self.out_now(tick) },
        }
    }

    /// The share of those out on a dry day who are out now.
    pub fn out_now(&self, tick: u64) -> f32 {
        let minutes = tick.saturating_sub(self.since);
        match self.cue {
            Some(c) => self.out * c.still_there(minutes),
            None => 1.0 - (1.0 - self.out) * STAY_IN.powf(minutes as f32 / 5.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everyone's own moment and the share still there are one rule; most go
    /// within 10 to 20 minutes of rain, in light rain a few stay.
    #[test]
    fn most_go_soon_and_nobody_all_at_once() {
        for cue in [Cue::Storm, Cue::Rain, Cue::Drizzle, Cue::Dusk, Cue::Closing] {
            let left = |m: u64| (0..1000).filter(|k| !cue.gone(m, (*k as f32 + 0.5) / 1000.0)).count() as f32 / 1000.0;
            for m in 0..40 {
                assert!((left(m) - cue.still_there(m)).abs() < 0.002, "{cue:?} after {m}: {} {}", left(m), cue.still_there(m));
                assert!(left(m) - left(m + 1) < 0.11, "{cue:?}: too many at once after {m} minutes");
            }
            assert_eq!(left(cue.last()), left(500), "{cue:?}");
        }
        assert!(Cue::Storm.still_there(12) == 0.0 && Cue::Storm.still_there(3) > 0.7);
        assert!(Cue::Rain.still_there(10) < 0.6 && Cue::Rain.still_there(20) == 0.0);
        assert!((0.05..0.2).contains(&Cue::Drizzle.still_there(60)));
    }

    /// The share out never jumps as rain comes and goes, and comes back
    /// little by little.
    #[test]
    fn they_come_back_little_by_little() {
        let mut r = Rain::default();
        let mut out = 1.0;
        for tick in 0..600u64 {
            let now = if (100..160).contains(&tick) || (200..204).contains(&tick) { Some(Cue::Rain) } else { None };
            r.note(now, tick);
            let o = r.out_now(tick);
            assert!((o - out).abs() < 0.08, "tick {tick}: {out} to {o}");
            out = o;
            match tick {
                99 => assert_eq!(o, 1.0),
                125 => assert_eq!(o, 0.0),
                170 => assert!((0.05..0.25).contains(&o), "ten minutes after: {o}"),
                199 => assert!((0.35..0.6).contains(&o), "forty minutes after: {o}"),
                500 => assert!(o > 0.95),
                _ => {}
            }
        }
    }
}
