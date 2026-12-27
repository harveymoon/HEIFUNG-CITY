//! [r46-boats] Which look the boats of a dock wear ([`Livery`]): what the
//! dock's card says, else its district's. A line between two terminals wears
//! its first terminal's, at both ends; a run to a town off the map its own.
//! Read when a boat is alongside, so a change shows at its next call.

use super::*;
use crate::livery::Livery;

impl World {
    /// The look of the boats that belong to building `b`, a dock or a
    /// fishery with a jetty of its own.
    pub fn dock_livery(&self, b: BuildingId) -> Livery {
        match self.ports.port_of(b) {
            Some(p) => p.livery.unwrap_or_else(|| self.districts.livery_at(p.center)),
            None => self.buildings.get(b).and_then(|x| self.lots.get(x.lot)).map_or(Livery::Plain, |l| self.districts.livery_at(l.center)),
        }
    }

    /// The look of ferry `s`: its line's.
    pub fn ship_livery(&self, s: &Ship) -> Livery {
        self.dock_livery(s.to.map_or(s.port, |t| self.ports.first_of(s.port, t)))
    }

    /// The card's pick for the boats of dock `b`; `None`: like the district.
    pub fn set_dock_livery(&mut self, b: BuildingId, pick: Option<Livery>) -> Result<Livery, String> {
        let p = self.ports.ports.values_mut().find(|p| p.building == Some(b)).ok_or("no such dock")?;
        if !p.kind.is_ferry() && !p.kind.is_fishing() {
            return Err(format!("a {}'s boats look the same everywhere", p.kind.label()));
        }
        p.livery = pick;
        Ok(self.dock_livery(b))
    }
}
