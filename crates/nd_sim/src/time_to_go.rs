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

    /// The share of those who go who are still there then.
    fn yet_to_go(self, minutes: u64) -> f32 {
        let (first, last, _) = self.times();
        1.0 - ((minutes as f32 - first) / (last - first)).clamp(0.0, 1.0)
    }

    /// The share of them all still there then.
    pub fn still_there(self, minutes: u64) -> f32 {
        let stay = self.times().2;
        stay + (1.0 - stay) * self.yet_to_go(minutes)
    }

    pub fn wet(self) -> bool {
        matches!(self, Cue::Storm | Cue::Rain | Cue::Drizzle)
    }
}

/// Of those the rain kept in, the share who still stay in five minutes after
/// it stops (or eases), and after every five minutes more: half are back in 40
/// minutes.
const STAY_IN: f32 = 0.92;

/// The rain (or snow) as those outdoors take it: saved with the weather,
/// kept up to date every tick (`Weather::watch_the_rain`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rain {
    /// How hard it falls; None: it is dry.
    pub cue: Option<Cue>,
    /// The tick it came on so, or stopped.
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
    /// It falls as `now` this tick (None: not at all). Harder than before it
    /// sends more of them in, lighter it lets a few out again.
    pub fn note(&mut self, now: Option<Cue>, tick: u64) {
        if now != self.cue {
            *self = Rain { cue: now, since: tick, out: self.out_now(tick) };
        }
    }

    /// The share of those out on a dry day who are out now.
    pub fn out_now(&self, tick: u64) -> f32 {
        let minutes = tick.saturating_sub(self.since);
        // (As many as don't mind it.)
        let stay = self.cue.map_or(1.0, |c| c.times().2);
        let still = match self.cue {
            Some(c) if self.out > stay => c.yet_to_go(minutes),
            _ => STAY_IN.powf(minutes as f32 / 5.0),
        };
        stay + (self.out - stay) * still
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

    /// Rain that eases to a drizzle lets the few out again who don't mind one,
    /// and sends them in when it hardens, a few at a time. (It counted as its
    /// hardest moment until it stopped: beaches stood empty for four hours
    /// after ten minutes of rain.)
    #[test]
    fn a_rain_that_eases_lets_a_few_out_again() {
        let mut r = Rain::default();
        let mut out = 1.0;
        for tick in 0..600u64 {
            let now = match tick {
                0..100 => None,
                100..200 | 400..500 => Some(Cue::Rain),
                _ => Some(Cue::Drizzle),
            };
            r.note(now, tick);
            let o = r.out_now(tick);
            assert!((o - out).abs() < 0.08, "tick {tick}: {out} to {o}");
            out = o;
            match tick {
                199 | 499 => assert_eq!(o, 0.0, "nobody is out in the rain"),
                240 => assert!((0.03..0.09).contains(&o), "they come out little by little: {o}"),
                399 | 599 => assert!((0.09..=0.12).contains(&o), "as many as don't mind a drizzle: {o}"),
                402 => assert!(o > 0.05, "not all in the first minute of it: {o}"),
                _ => {}
            }
        }
    }
}
