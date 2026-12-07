//! [r31-island] (PT31-1) Ground cleared for what is built on it.
//!
//! The wild trees, scrub and rocks are drawn wherever the ground is open:
//! off the roads and outside every zone (`nd_app` `render/ground.rs`). A
//! large paved facility often stands outside every zone: an airport's lot,
//! a port, a rail yard, a car park or a stadium whose ground left its zone
//! when it was put down. Its whole footprint is cleared from the day the
//! site starts (the lot exists from then), so no tree comes up through the
//! tarmac. Nothing is saved: the footprints are read from the world, so a
//! saved city is cleared on load.

use super::*;

impl World {
    /// The outlines the open-ground scatter and the forest keep off besides
    /// the zones: every lot outside a zone or under one of the city's own
    /// buildings (airfields, ports, yards, car parks, plazas, stadiums,
    /// landmarks), and the footprints of the airports, ports and rail
    /// facilities themselves (in case a lot of theirs is missing). Each
    /// outline is a closed polygon in world metres.
    pub fn cleared_ground(&self) -> Vec<Vec<Vec2>> {
        let mut out: Vec<Vec<Vec2>> = self
            .lots
            .values()
            .filter(|l| l.polygon.len() >= 3 && (!self.zones.contains_key(l.zone) || self.is_city_ground(l)))
            .map(|l| l.polygon.clone())
            .collect();
        out.extend(self.airports.airports.values().map(|a| a.footprint()));
        out.extend(self.ports.ports.values().map(|p| p.footprint()));
        out.extend(self.facilities.values().map(|f| f.footprint()));
        out
    }

    /// A hash of [`World::cleared_ground`] for the renderer to notice a
    /// change (a new airfield, a car park put down, a yard pulled down).
    pub fn cleared_ground_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut poly = |pts: &[Vec2]| {
            pts.len().hash(&mut h);
            for p in pts {
                (p.x.to_bits(), p.y.to_bits()).hash(&mut h);
            }
        };
        for l in self.lots.values().filter(|l| l.polygon.len() >= 3 && (!self.zones.contains_key(l.zone) || self.is_city_ground(l))) {
            poly(&l.polygon);
        }
        for a in self.airports.airports.values() {
            poly(&a.corners());
        }
        for p in self.ports.ports.values() {
            poly(&p.corners());
        }
        for f in self.facilities.values() {
            poly(&f.corners());
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airport::AirportSize;
    use crate::world::test_util::rect;

    fn town() -> World {
        let mut w = World::new(WorldConfig { seed: 5, emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.economy.treasury = 2_000_000.0;
        w.add_road(&[Vec2::new(-880.0, 0.0), Vec2::new(880.0, 0.0)], 1, 1);
        w.add_road(&[Vec2::new(-880.0, 120.0), Vec2::new(880.0, 120.0)], 1, 1);
        for x in [-880.0, -300.0, 300.0, 880.0] {
            w.add_road(&[Vec2::new(x, 0.0), Vec2::new(x, 120.0)], 1, 1);
        }
        w.add_zone(rect(-870.0, -60.0, 1740.0, 52.0), LandUse::Residential);
        w
    }

    fn inside_any(polys: &[Vec<Vec2>], p: Vec2) -> bool {
        polys.iter().any(|poly| crate::zoning::point_in_polygon(p, poly))
    }

    /// An airfield's whole field (runway ends, apron, terminal) is cleared
    /// from the moment it is placed; the open land beside it is not.
    #[test]
    fn an_airfield_clears_its_whole_field() {
        let mut w = town();
        let before = w.cleared_ground_key();
        assert!(!inside_any(&w.cleared_ground(), Vec2::new(0.0, 520.0)));
        w.place_airport(AirportSize::Airfield, Vec2::new(0.0, 520.0), Some(180.0)).expect("an airfield north of town");
        let a = w.airports.airports.values().next().expect("the airfield");
        let polys = w.cleared_ground();
        // Its corners (pulled in a little) and its middle are cleared.
        for c in a.corners() {
            assert!(inside_any(&polys, c.lerp(a.center, 0.05)), "corner {c} of the field is not cleared");
        }
        assert!(inside_any(&polys, a.center));
        // The open country well clear of it is not.
        assert!(!inside_any(&polys, a.center + Vec2::new(0.0, 900.0)));
        assert_ne!(w.cleared_ground_key(), before, "the renderer must see the change");
    }

    /// Zoned homes are not listed (the zones keep the trees off them already).
    #[test]
    fn zoned_lots_are_left_to_their_zone() {
        let w = town();
        assert!(!w.lots.is_empty());
        let polys = w.cleared_ground();
        assert!(w.lots.values().all(|l| !inside_any(&polys, l.center)));
    }
}
