//! [r27-crossings] Danger to people on foot, by street: the last week's near
//! misses and people hit, by cause, for the player to see and fix.
//!
//! Harvey (2026-12-04): "dont expect cars to stop for you, the streets are
//! dangerous, the player needs to be responsible for making safe crosswalks
//! and addressing bad street design". Drivers stop for people on crosswalks
//! and brake for someone in their lane, nothing more
//! (`crossing_rule::lane_to_person`), so on a long busy street with no
//! crossing people jaywalk and some get hit. This module keeps the record
//! (`Pedestrians::danger`), puts a hit in the news, and sums it per street
//! (`World::people_danger`) for the "Danger to people" map layer: "12 near
//! misses, 2 hit this week, most jaywalking: no crossing within 300 m".

use super::World;
use crate::pedestrians::{DangerMark, PedCause, DANGER_KEEP_TICKS};
use crate::roads::SegmentId;
use glam::Vec2;
use std::collections::BTreeMap;

/// One street's danger to people over the last week.
#[derive(Clone, Debug)]
pub struct StreetDanger {
    pub segment: SegmentId,
    pub name: String,
    pub near_misses: u32,
    pub hit: u32,
    /// Near misses and hits by `PedCause as usize`.
    pub by_cause: [u32; 3],
    /// Of them, a driver who did not stop for someone on a crosswalk.
    pub driver_fault: u32,
    /// Where most of them happened (their mean position).
    pub at: Vec2,
    /// Metres from there to the nearest crosswalk or footbridge.
    pub nearest_crossing_m: f32,
}

impl StreetDanger {
    /// The cause of most of them.
    pub fn main_cause(&self) -> PedCause {
        [PedCause::Crosswalk, PedCause::Unmarked, PedCause::Jaywalk].into_iter().max_by_key(|c| (self.by_cause[*c as usize], *c as usize)).unwrap_or_default()
    }

    /// "dangerous for people: 12 near misses, 2 hit this week, most
    /// jaywalking: no crossing within 300 m".
    pub fn summary(&self) -> String {
        let mut s = format!("dangerous for people: {} near miss{}, {} hit this week", self.near_misses, if self.near_misses == 1 { "" } else { "es" }, self.hit);
        match self.main_cause() {
            PedCause::Jaywalk if self.nearest_crossing_m.is_finite() => s += &format!(", most jaywalking: no crossing within {:.0} m", (self.nearest_crossing_m / 10.0).round() * 10.0),
            PedCause::Jaywalk => s += ", most jaywalking: no crossing anywhere near",
            PedCause::Crosswalk => s += &format!(", most on a crosswalk ({} by drivers who did not stop)", self.driver_fault),
            PedCause::Unmarked => s += ", most on an unmarked crossing (nobody gives way there)",
        }
        s
    }
}

impl World {
    /// Keep a near miss or a hit on the week's record.
    pub(super) fn note_danger(&mut self, m: DangerMark) {
        let p = &mut self.peds;
        let k = m.cause as usize;
        if m.hurt {
            p.hit_by_cause[k] += 1;
        } else {
            p.near_by_cause[k] += 1;
        }
        let keep_from = m.tick.saturating_sub(DANGER_KEEP_TICKS);
        p.danger.retain(|d| d.tick >= keep_from);
        p.danger.push(m);
    }

    /// The street a road segment index names, or "the street".
    fn danger_street_name(&self, segment: u32) -> String {
        let sid = SegmentId(segment);
        if self.roads.try_segment(sid).is_none() {
            return "the street".into();
        }
        self.streets.of(sid).map(|s| s.name.clone()).unwrap_or_else(|| "the street".into())
    }

    /// Metres from `p` to the nearest crosswalk (a junction's, a zebra, a
    /// push button) or footbridge.
    pub fn nearest_safe_crossing_m(&self, p: Vec2) -> f32 {
        self.walk.crossings.iter().filter(|c| (c.marked() && !c.shut) || c.bridged).map(|c| c.mid.distance(p)).fold(f32::INFINITY, f32::min)
    }

    /// A person hit by a car is news: who, where, and whose risk it was.
    pub(super) fn people_hit_news(&mut self, ped: crate::citizens::CitizenId, pos: Vec2, segment: u32, cause: PedCause) {
        let Some(name) = self.citizens.get(ped).map(|c| c.name.clone()) else { return };
        let street = self.danger_street_name(segment);
        let text = match cause {
            PedCause::Jaywalk => {
                let m = self.nearest_safe_crossing_m(pos);
                let far = if m.is_finite() { format!("the nearest crossing is {:.0} m away", (m / 10.0).round() * 10.0) } else { "there is no crossing".into() };
                format!("🚑 {name} was hit by a car jaywalking across {street}: {far}.")
            }
            PedCause::Crosswalk => format!("🚑 {name} was hit by a car on a crosswalk on {street}. The driver did not stop."),
            PedCause::Unmarked => format!("🚑 {name} was hit by a car crossing {street} where nothing is painted and nobody gives way."),
        };
        self.social.push_news(self.clock.tick, text, pos, None);
    }

    /// [r27-crossings] Every street with near misses or people hit in the
    /// last week, worst first (people hit count five near misses).
    pub fn people_danger(&self) -> Vec<StreetDanger> {
        let from = self.clock.tick.saturating_sub(DANGER_KEEP_TICKS);
        let mut by: BTreeMap<u32, (u32, u32, [u32; 3], u32, Vec2)> = BTreeMap::new();
        for d in self.peds.danger.iter().filter(|d| d.tick >= from && d.segment != u32::MAX) {
            let e = by.entry(d.segment).or_insert((0, 0, [0; 3], 0, Vec2::ZERO));
            if d.hurt {
                e.1 += 1;
            } else {
                e.0 += 1;
            }
            e.2[d.cause as usize] += 1;
            e.3 += d.driver_fault as u32;
            e.4 += d.pos;
        }
        let mut out: Vec<StreetDanger> = by
            .into_iter()
            .filter(|(s, _)| self.roads.try_segment(SegmentId(*s)).is_some_and(|g| g.alive))
            .map(|(s, (near, hit, by_cause, fault, sum))| {
                let at = sum / (near + hit).max(1) as f32;
                StreetDanger { segment: SegmentId(s), name: self.danger_street_name(s), near_misses: near, hit, by_cause, driver_fault: fault, at, nearest_crossing_m: self.nearest_safe_crossing_m(at) }
            })
            .collect();
        out.sort_by(|a, b| (b.hit * 5 + b.near_misses).cmp(&(a.hit * 5 + a.near_misses)).then(a.segment.0.cmp(&b.segment.0)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WorldConfig;

    /// A week's near misses and a person hit on one street sum up on it,
    /// worst cause first, with how far the nearest crossing is; the hit is
    /// in the news; a mark older than a week drops off.
    #[test]
    fn a_street_where_people_are_hit_says_so_and_the_news_tells_it() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2, 2);
        w.add_road(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
        let (sid, _, _) = w.roads.nearest_street(Vec2::new(100.0, 0.0)).expect("the street");
        let tick = w.clock.tick + 20_000;
        w.clock.tick = tick;
        let at = Vec2::new(100.0, 1.0);
        let mark = |hurt: bool, cause: PedCause, ago: u64| DangerMark { tick: tick - ago, pos: at, segment: sid.0, hurt, cause, driver_fault: cause == PedCause::Crosswalk };
        w.note_danger(mark(false, PedCause::Jaywalk, DANGER_KEEP_TICKS + 10));
        for i in 0..5 {
            w.note_danger(mark(false, PedCause::Jaywalk, 100 + i));
        }
        w.note_danger(mark(false, PedCause::Crosswalk, 50));
        w.note_danger(mark(true, PedCause::Jaywalk, 5));
        let d = w.people_danger();
        assert_eq!(d.len(), 1, "{d:?}");
        let s = &d[0];
        assert_eq!((s.near_misses, s.hit), (6, 1), "the week-old one dropped off: {s:?}");
        assert_eq!(s.main_cause(), PedCause::Jaywalk);
        assert!(s.summary().starts_with("dangerous for people: 6 near misses, 1 hit this week, most jaywalking: no crossing within"), "{}", s.summary());
        assert_eq!(w.peds.hit_by_cause, [0, 0, 1]);
        assert_eq!(w.peds.near_by_cause, [1, 0, 6]);
        let id = w.citizens.insert(crate::citizens::Citizen::newcomer("Ana Ruiz".into(), 4242, 35, None, None, at, 0));
        w.people_hit_news(id, at, sid.0, PedCause::Jaywalk);
        let news = w.social.news.last().map(|n| n.text.clone()).unwrap_or_default();
        assert!(news.contains("Ana Ruiz was hit by a car jaywalking across") && news.contains("m away"), "{news}");
    }
}
