//! [r32-econ] May the land market touch this building? The one gate every
//! buyer asks (refactor Step 7.2): a buy-out, a site's plots, a corp's
//! block, the air over a neighbour, the market's rebuild for a new tier.
//! A refusal says why, for the inspector's "why not".

use super::*;
use crate::estate::{OwnerId, OwnerKind};

/// What the market wants to do with a building.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketAction {
    /// Buy it outright (to rebuild it, keep it, or join its plot to a site).
    Buy,
    /// Buy it for `buyer`'s own site: what the buyer owns already passes
    /// (a corp's block over its own holdings), unless it is a kept trade.
    BuyFor(OwnerId),
    /// Buy the air over it: it keeps standing, so a works the district's
    /// story bars may still sell (a supertall's neighbour).
    BuyAirRights,
    /// Tear it down and rebuild it for another tier (`develop.rs`).
    Retier,
}

/// Why the market may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketRefusal {
    Gone,
    NotOperating,
    /// Put up by the city or the player, not grown by the market.
    NotGrown,
    /// A park or civic ground.
    CityGround,
    /// A kind that stands as what it is (`MarketRole::kept`).
    Kept(BusinessKind),
    /// A home its owners bought outright and live in.
    OwnerOccupied,
    /// Its own site's plots are still being bought.
    Assembling,
    LeagueTower,
    Megablock,
    /// [r46-estates] A block of a housing estate: they stand or fall
    /// together.
    EstateBlock,
    /// [r46-estates] Its plot is sold: an estate's developer clears the
    /// ground.
    SoldForEstate,
    /// Held by an owner who does not sell (a billionaire, a family, a corp,
    /// a university).
    HeldBy(&'static str),
    /// In a historic district that holds what stands as it is.
    Frozen,
    /// A works the district's story bars: its owner turns it into shops.
    WorksBarred,
}

impl MarketRefusal {
    /// The inspector's "why not", in a few words.
    pub fn why(self) -> String {
        match self {
            MarketRefusal::Gone => "it is gone".into(),
            MarketRefusal::NotOperating => "it is being built, or out of use".into(),
            MarketRefusal::NotGrown => "the city's or the player's, not the market's".into(),
            MarketRefusal::CityGround => "a park or civic ground".into(),
            MarketRefusal::Kept(k) => format!("a {} stands as what it is", k.label()),
            MarketRefusal::OwnerOccupied => "a home its owners bought outright".into(),
            MarketRefusal::Assembling => "its owner is still buying the plots for it".into(),
            MarketRefusal::LeagueTower => "a league tower".into(),
            MarketRefusal::Megablock => "a corp's mega-block".into(),
            MarketRefusal::EstateBlock => "a block of a housing estate, built and kept as one".into(),
            MarketRefusal::SoldForEstate => "sold already: a developer is clearing the ground for an estate".into(),
            MarketRefusal::HeldBy(who) => format!("{who} does not sell"),
            MarketRefusal::Frozen => "the historic district holds it as it is".into(),
            MarketRefusal::WorksBarred => "a works the district bars: its owner is turning it into shops".into(),
        }
    }
}

impl World {
    /// May the market do `action` to building `bid`? `Ok` or the reason it
    /// may not. Buyers add their own wants (a low building, a plain plot)
    /// on top; who may sell at all is decided here.
    pub fn may(&self, bid: BuildingId, action: MarketAction) -> Result<(), MarketRefusal> {
        let Some(b) = self.buildings.get(bid) else { return Err(MarketRefusal::Gone) };
        let kept = || match b.business() {
            Some(z) if z.kind.market_role().kept() => Err(MarketRefusal::Kept(z.kind)),
            _ => Ok(()),
        };
        if b.plot.housing.is_some() {
            return Err(MarketRefusal::EstateBlock);
        }
        if !self.estate.housing.is_empty() && self.lots.get(b.lot).is_some_and(|l| self.sold_for_housing(l.center)) {
            return Err(MarketRefusal::SoldForEstate);
        }
        match action {
            MarketAction::Retier => {
                if !b.is_grown() {
                    return Err(MarketRefusal::NotGrown);
                }
                if self.district_frozen(b.lot) {
                    return Err(MarketRefusal::Frozen);
                }
                if b.plot.tower.is_some() {
                    return Err(MarketRefusal::LeagueTower);
                }
                if b.plot.megablock.is_some() {
                    return Err(MarketRefusal::Megablock);
                }
                return kept();
            }
            MarketAction::BuyFor(buyer) => {
                kept()?;
                if b.plot.owner == Some(buyer) {
                    return Ok(());
                }
            }
            MarketAction::Buy | MarketAction::BuyAirRights => {}
        }
        if !b.operating() {
            return Err(MarketRefusal::NotOperating);
        }
        if !b.is_grown() {
            return Err(MarketRefusal::NotGrown);
        }
        if b.land_use == LandUse::Park || b.land_use == LandUse::Civic {
            return Err(MarketRefusal::CityGround);
        }
        kept()?;
        // A home bought outright is not for sale while its owners hold it
        // (an empty mansion, its billionaire dead, is).
        if b.plot.form.is_some_and(|f| f.owner_occupied()) && b.plot.owner.is_some() {
            return Err(MarketRefusal::OwnerOccupied);
        }
        if !b.plot.pending_lots.is_empty() {
            return Err(MarketRefusal::Assembling);
        }
        if b.plot.tower.is_some() {
            return Err(MarketRefusal::LeagueTower);
        }
        if let Some((_, o)) = self.owner_of(bid) {
            let who = match o.kind {
                OwnerKind::Elite { .. } => Some("a billionaire"),
                OwnerKind::Household { .. } => Some("the family living there"),
                OwnerKind::MegaCorp { .. } => Some("a mega-corp"),
                OwnerKind::University { .. } => Some("a university"),
                _ => None,
            };
            if let Some(who) = who {
                return Err(MarketRefusal::HeldBy(who));
            }
        }
        if self.district_frozen(b.lot) {
            return Err(MarketRefusal::Frozen);
        }
        // A works where no industry may go up is nobody's purchase: a buyer
        // would rebuild it as a works (its owner turns it into shops
        // instead, `convert_empire_works`). Its air rights may still sell.
        if action != MarketAction::BuyAirRights && self.works_barred(bid) {
            return Err(MarketRefusal::WorksBarred);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// [r32-econ] Refactor rule 1 for `Building::business` (Step 7.3): a
    /// standing building changes trade through `World::set_business` or
    /// `World::retool_business`. The raw `put_business` / `take_business`
    /// stay where they are today (fitting out new buildings, and the few
    /// rebuild paths filed in todo.md); a new file using them fails here.
    #[test]
    fn raw_business_writes_stay_where_they_are() {
        const ALLOWED: &[&str] = &[
            "buildings.rs", "ledger.rs", "industry.rs", "cargo_hubs.rs", "construction.rs", "corp.rs", "develop.rs", "growth.rs", "owners.rs", "price.rs", "parking.rs", "parking_market.rs", "taxis.rs", "towers.rs", "trains.rs",
            // [r33-fixes] the testkit's fixture helper (other crates' tests)
            "test_util.rs",
        ];
        // [r33-fixes] Every crate of the workspace, not only nd_sim: the
        // writes are crate-private, and other crates' fixtures use
        // `nd_sim::testkit::fit_business`.
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let mut stack = vec![crates];
        let mut bad = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                if p.is_dir() {
                    if name != "target" && !name.starts_with('.') {
                        stack.push(p);
                    }
                } else if name.ends_with(".rs") && !name.contains("tests") && !(ALLOWED.contains(&name.as_str()) && p.components().any(|c| c.as_os_str() == "nd_sim")) {
                    let text = std::fs::read_to_string(&p).unwrap();
                    // Unit tests at the foot of a file may fit fixtures out.
                    let code = text.split("#[cfg(test)]").next().unwrap_or("");
                    for (i, l) in code.lines().enumerate() {
                        if l.contains(".put_business(") || l.contains(".take_business(") {
                            bad.push(format!("{}:{}", p.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "change a standing building's trade with World::set_business or World::retool_business: {bad:?}");
        let b = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/buildings.rs")).unwrap();
        assert!(b.contains("pub(crate) fn put_business(") && b.contains("pub(crate) fn take_business("), "the raw business writes stay crate-private");
    }
}
