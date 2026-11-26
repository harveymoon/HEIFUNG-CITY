//! [economy] The waterfront: recreational marinas and fishing ports on
//! docks the player places (Build > Water). They stand on the shore like
//! the shipping ports and ferry terminals (`ports::Port::plan` finds the
//! waterline, sets the yard back on dry land and builds a pier out into
//! open water; a lake will do for these), and the city pays for the quay.
//! An operator runs each on its takings: a marina lets berths to the
//! wealthy households around (a large one also takes yachts from anywhere
//! in town and keeps a clubhouse, a place to go out), a fishing port lands
//! fish for the gutting sheds, the fish-stick factory and the fish
//! markets. An operator that goes under is replaced by a new one taking
//! the lease (the dock stays). Marinas raise the land value around them
//! and draw seafood restaurants (`crate::pressure`).
//!
//! Boats: sailing boats and motor yachts go out for a few hours by day.
//! They are ships of the port model (`ports::Ship`, not saved), drawn
//! moving; the rest lie at their berths (drawn with the dock,
//! `nd_procgen::terrain`). [fishing] Trawlers are the fishing fleets of
//! `crate::fishing` (`world/fishing.rs`): out to the grounds in the
//! morning, home in the afternoon, their berths empty while they are out.

use super::*;
use crate::ports::{PortKind, ShipKind};

/// Daily fee for a small boat's berth, and a yacht's at a large marina.
pub const BERTH_FEE: f32 = 20.0;
pub const YACHT_FEE: f32 = 32.0;
/// Rich households keep a boat at a marina within this.
pub const MARINA_CATCHMENT: f32 = 1500.0;
/// The float a new operator starts with: boats and nets to buy.
pub const OPERATOR_FLOAT: f32 = 1500.0;
/// Land value a marina lends the streets around: (radius, lift).
pub fn marina_lift(kind: PortKind) -> (f32, f32) {
    match kind {
        PortKind::MarinaLarge => (320.0, 0.14),
        _ => (220.0, 0.08),
    }
}

/// Minutes a boat stays at the far end of its trip: hauling nets, or at
/// anchor.
pub fn boat_dwell(kind: ShipKind) -> u32 {
    match kind {
        ShipKind::FishingBoat => 300,
        ShipKind::Yacht => 70,
        ShipKind::Sailboat => 40,
        _ => 0,
    }
}



impl World {
    /// Put an operator on a dock: a fresh business of the dock's kind with
    /// its float. `again`: the last one went under.
    pub(super) fn lease_dock(&mut self, id: BuildingId, kind: PortKind, again: bool) {
        let Some(bk) = kind.business() else { return };
        let Some(b) = self.buildings.get_mut(id) else { return };
        let mut z = Business::new(bk, b.jobs);
        z.money = OPERATOR_FLOAT;
        z.origin = Some(if again {
            format!("A new operator took over the lease of this {} after the last one went under.", kind.label())
        } else {
            format!("The city built this {}; an operator runs it on its takings.", kind.label())
        });
        b.condition = b.condition.max(0.8);
        // [ledger] The old operator's till wound up, the new one's float in.
        self.replace_business(id, z);
        self.events.push(SimEvent::BuildingChanged(id));
    }

    /// Midnight: closed operators replaced, berth fees collected.
    pub(super) fn waterfront_daily(&mut self) {
        let docks: Vec<(BuildingId, PortKind, Vec2)> = self.ports.ports.values().filter(|p| p.kind.business().is_some()).filter_map(|p| p.building.map(|b| (b, p.kind, p.center))).collect();
        for &(b, kind, _) in &docks {
            let relet = self.buildings.get(b).and_then(|x| x.business.as_ref()).is_none_or(|z| z.closed && z.broke_days >= 3);
            if relet && self.buildings.contains_key(b) {
                self.lease_dock(b, kind, true);
            }
        }
        let mut fees_total = 0.0;
        // [pt-visual] Each billionaire keeps a superyacht at the large
        // marina nearest home (fictional people: the town's own elite).
        let large: Vec<(BuildingId, Vec2)> = docks.iter().filter(|(b, k, _)| *k == PortKind::MarinaLarge && self.buildings.get(*b).and_then(|x| x.business.as_ref()).is_some_and(|z| !z.closed)).map(|(b, _, at)| (*b, *at)).collect();
        let mut supers: std::collections::HashMap<BuildingId, u8> = std::collections::HashMap::new();
        if !large.is_empty() {
            for e in &self.estate.elites {
                let home = self.citizens.get(e.citizen).and_then(|c| c.home).or(e.mansion).and_then(|b| self.building_lot(b)).map(|l| l.center);
                let Some(home) = home else { continue };
                if let Some((b, _)) = large.iter().min_by(|x, y| x.1.distance(home).total_cmp(&y.1.distance(home)).then(x.0.cmp(&y.0))) {
                    let n = supers.entry(*b).or_insert(0);
                    *n = (*n + 1).min(crate::ports::MAX_SUPERYACHTS);
                }
            }
        }
        let owners_all = self.marina_owners();
        let mut moored: Vec<(BuildingId, crate::ports::Moored)> = Vec::new();
        for (b, kind, _) in docks {
            if !kind.is_marina() || self.buildings.get(b).and_then(|x| x.business.as_ref()).is_none_or(|z| z.closed) {
                if kind.is_marina() {
                    moored.push((b, crate::ports::Moored::default()));
                }
                continue;
            }
            let berths = kind.berths() as usize;
            // [r18-water] Owners near the water keep a small boat here; a
            // large marina also draws yachts from the rich anywhere in town
            // (`World::marina_owners`, shared with the private boats).
            let owners: Vec<(crate::citizens::HouseholdId, f32)> = owners_all.iter().find(|(x, _)| *x == b).map(|(_, o)| o.clone()).unwrap_or_default();
            moored.push((b, crate::ports::Moored { berths_let: owners.len().min(berths) as u16, superyachts: supers.get(&b).copied().unwrap_or(0) }));
            let mut fees = 0.0;
            let to = self.business_account(b).unwrap_or(Account::Outside);
            for (h, fee) in owners {
                if self.households.get(h).is_some_and(|hh| hh.money > fee * 5.0) {
                    fees += self.transfer(Account::Household(h), to, fee, Kind::Fees);
                }
            }
            if let Some(z) = self.buildings.get_mut(b).and_then(|x| x.business.as_mut()) {
                z.revenue_today += fees;
            }
            fees_total += fees;
        }
        self.scene.berth_fees_today = fees_total;
        for p in self.ports.ports.values_mut() {
            if let Some(m) = p.building.and_then(|b| moored.iter().find(|(x, _)| *x == b)) {
                p.moored = Some(m.1);
            }
        }
    }

    /// Every ten minutes: the boats out on the water counted. [r18-water]
    /// The marinas' pleasure boats are the residents' own now
    /// (`world/boats.rs`), out on trips of their owners'; a marina no
    /// longer sends out nameless sailing boats and yachts of its own.
    pub(super) fn step_boats(&mut self) {
        let tick = self.clock.tick;
        if tick % 10 != 6 {
            return;
        }
        // [fishing] Trawlers at sea count too.
        self.scene.boats_out = (self.boats.out() + self.fishing.fleets.values().map(|f| f.at_sea()).sum::<usize>()) as u32;
    }
}

#[cfg(test)]
#[path = "waterfront_tests.rs"]
mod tests;
