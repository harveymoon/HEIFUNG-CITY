//! [r37-econ] (audit item 62, refactor review Step 7.4, first part) The one
//! bar a standing building next door must clear before a buyer assembling a
//! site (a tower, an HQ, a mansion, a densify block, a firm growing next
//! door, a campus, a car park) may take its plot. Each buyer keeps its own
//! numbers in a [`PlotBar`]; the test itself is written once.
//! (Still to come from Step 7.4: `acquire_site(AcquireRequest)` with the
//! rehousing gate on the primary plot too; see todo.md.)

use super::*;

/// What a buyer will take standing on a plot it wants.
#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct PlotBar {
    /// Most floors it will buy and pull down.
    pub max_floors: u8,
    /// Nothing High-tier.
    pub below_high: bool,
    /// Only a building no owner holds (the market's own stock).
    pub unowned: bool,
    /// Only a plain building: no form of its own (no mall, mansion, tower).
    pub no_form: bool,
    /// Not one this owner already holds.
    pub not_owner: Option<OwnerId>,
}

impl PlotBar {
    /// Anything the market may sell: no other bar.
    pub const ANY: PlotBar = PlotBar { max_floors: u8::MAX, below_high: false, unowned: false, no_form: false, not_owner: None };
}

impl World {
    /// May a buyer with `bar` take the building `b` standing on a plot it
    /// wants: the market may sell it, it is no merged site, and it clears
    /// the buyer's bar.
    pub(in crate::world) fn neighbour_building_ok(&self, b: BuildingId, bar: &PlotBar) -> bool {
        let Some(x) = self.buildings.get(b) else { return false };
        self.may(b, MarketAction::Buy).is_ok()
            && !x.plot.merged()
            && x.floors <= bar.max_floors
            && (!bar.below_high || x.tier != Tier::High)
            && (!bar.unowned || x.plot.owner.is_none())
            && (!bar.no_form || x.plot.form.is_none())
            && (bar.not_owner.is_none() || x.plot.owner != bar.not_owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::test_util::{built, rect};

    /// [r37-econ] (audit item 62) One bar for the building next door: each
    /// field of a buyer's `PlotBar` keeps out what it says, and nothing else.
    #[test]
    fn one_bar_for_the_building_next_door() {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        w.add_road(&[Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1, 1);
        w.add_zone(rect(-200.0, 8.0, 160.0, 60.0), LandUse::Residential);
        let lot = w.lots.iter().find(|(_, l)| l.usable() && l.land_use == LandUse::Residential).map(|(id, _)| id).unwrap();
        let b = built(&mut w, lot).expect("a building");
        w.buildings[b].floors = 3;
        w.buildings[b].tier = Tier::High;
        assert_eq!(w.neighbour_building_ok(b, &PlotBar::ANY), w.may(b, MarketAction::Buy).is_ok());
        if w.may(b, MarketAction::Buy).is_err() {
            return;
        }
        assert!(!w.neighbour_building_ok(b, &PlotBar { max_floors: 2, ..PlotBar::ANY }), "too tall");
        assert!(!w.neighbour_building_ok(b, &PlotBar { below_high: true, ..PlotBar::ANY }), "too dear");
        w.buildings[b].tier = Tier::Low;
        assert!(w.neighbour_building_ok(b, &PlotBar { max_floors: 3, below_high: true, unowned: true, no_form: true, ..PlotBar::ANY }));
        w.buildings[b].plot.form = Some(crate::estate::Form::Merged);
        assert!(!w.neighbour_building_ok(b, &PlotBar { no_form: true, ..PlotBar::ANY }), "a form of its own");
    }
}
