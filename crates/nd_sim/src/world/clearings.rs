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
    /// the zones: the paved ground outside them, every lot under a
    /// building that is not green (`is_paved_lot`: airfields, ports, yards,
    /// car parks, plazas, stadiums, landmarks), and the footprints of the
    /// airports, ports and rail facilities themselves (in case a lot of
    /// theirs is missing). Each outline is a closed polygon in world metres.
    pub fn cleared_ground(&self) -> Vec<Vec<Vec2>> {
        let mut out: Vec<Vec<Vec2>> = self.lots.values().filter(|l| self.is_paved_lot(l)).map(|l| l.polygon.clone()).collect();
        out.extend(self.airports.airports.values().map(|a| a.footprint()));
        out.extend(self.ports.ports.values().map(|p| p.footprint()));
        out.extend(self.facilities.values().map(|f| f.footprint()));
        // [r34-offroad] The military base.
        out.extend(self.military.base.iter().map(|b| b.footprint()));
        out
    }

    /// [r33-fixes] (r31 review (p)) A lot whose ground is cleared: outside
    /// a zone (or under one of the city's own buildings), with something
    /// built on it that is not green. An empty lot outside the zones, a
    /// park, a nature park or a garden keeps its trees (every lot outside a
    /// zone was cleared before).
    pub fn is_paved_lot(&self, l: &crate::zoning::Lot) -> bool {
        l.polygon.len() >= 3
            && (!self.zones.contains_key(l.zone) || self.is_city_ground(l))
            && l.building.and_then(|b| self.buildings.get(b)).is_some_and(|b| b.land_use != LandUse::Park)
    }

    /// [r33-fixes] (r31 review (p)) A cheap stamp of what the cleared
    /// ground depends on (the lots, the buildings, the roads and zones,
    /// the facilities, the plan and the day): the renderer works out
    /// [`World::cleared_ground_key`], which visits every lot, only when
    /// this moves, not on every change of the city on screen.
    pub fn cleared_ground_stamp(&self) -> u64 {
        let parts = [
            self.lots.len() as u64,
            self.buildings.len() as u64,
            self.roads.version,
            self.zones.len() as u64,
            self.airports.airports.len() as u64,
            self.ports.ports.len() as u64,
            self.facilities.len() as u64,
            self.military.base.as_ref().map_or(0, |b| b.step as u64),
            self.plan_version,
            self.clock.day(),
        ];
        parts.iter().fold(0xC1EA_u64, |h, x| crate::hash::mix2(h, *x))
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
        for l in self.lots.values().filter(|l| self.is_paved_lot(l)) {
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
        for b in self.military.base.iter() {
            poly(&b.corners());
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

    /// [r33-fixes] (r31 review (p)) Ground outside the zones with nothing
    /// paved on it keeps its trees: an empty lot and a park are not
    /// cleared; a car park put down there is.
    #[test]
    fn only_paved_ground_outside_the_zones_is_cleared() {
        let mut w = town();
        let (id, l) = w.lots.iter().find(|(_, l)| l.building.is_none()).map(|(id, l)| (id, l.clone())).expect("a lot");
        w.lots[id].zone = Default::default();
        assert!(!w.zones.contains_key(w.lots[id].zone), "now outside every zone");
        assert!(!inside_any(&w.cleared_ground(), l.center), "an empty lot outside the zones keeps its trees");
        let b = w.buildings.insert(crate::buildings::Building::new(id, LandUse::Park, 1, crate::buildings::Tier::Low, 3, "Test Park".into(), 0, 0.5));
        w.lots[id].building = Some(b);
        assert!(!inside_any(&w.cleared_ground(), l.center), "a park keeps its trees");
        let stamp = w.cleared_ground_stamp();
        let key = w.cleared_ground_key();
        w.buildings[b].land_use = LandUse::Commercial;
        assert!(inside_any(&w.cleared_ground(), l.center), "paved ground is cleared");
        assert_ne!(w.cleared_ground_key(), key);
        let _ = stamp;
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
