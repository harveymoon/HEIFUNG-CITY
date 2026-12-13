//! [r37-app] (audit 23) The one table of what the remote API can name and
//! select: every `Selection` kind with the field a command names it by
//! (and its aliases), and the key `selection()` reports it under. `select`,
//! `inspect`, `follow`, `zoom_to`, `gift` and the camera's `follow` all
//! turn ids into a `Selection` here, so they accept the same kinds, and
//! every key a reply reports is accepted back.

use serde_json::Value;

use super::view::{field, key_from};
use crate::sim::Sim;
use crate::tools::{Depth, Selection};

/// One kind: the key replies report it under (`selection().kind`), then
/// the other field names a command may use for it.
pub struct SelectKind {
    pub key: &'static str,
    pub aliases: &'static [&'static str],
}

/// Every selection kind the API names, in the order a command's fields are
/// tried. `Selection::None` has no row.
pub const KINDS: &[SelectKind] = &[
    SelectKind { key: "toll", aliases: &[] },
    SelectKind { key: "road", aliases: &["segment"] },
    SelectKind { key: "citizen", aliases: &[] },
    SelectKind { key: "building", aliases: &[] },
    SelectKind { key: "car", aliases: &[] },
    SelectKind { key: "parked_car", aliases: &["vehicle"] },
    SelectKind { key: "bot", aliases: &[] },
    SelectKind { key: "train", aliases: &[] },
    SelectKind { key: "metro_train", aliases: &["metro"] },
    SelectKind { key: "unit", aliases: &[] },
    SelectKind { key: "ship", aliases: &[] },
    SelectKind { key: "drone", aliases: &[] },
    SelectKind { key: "box", aliases: &[] },
    SelectKind { key: "machine", aliases: &[] },
    SelectKind { key: "boat", aliases: &[] },
    SelectKind { key: "food_truck", aliases: &[] },
    SelectKind { key: "rv", aliases: &[] },
];

/// The key a selection is reported under (`None` for no selection).
pub fn key_of(sel: Selection) -> Option<&'static str> {
    Some(match sel {
        Selection::None => return None,
        Selection::Toll(_) => "toll",
        Selection::Road(_) => "road",
        Selection::Citizen(_) => "citizen",
        Selection::Building(_) => "building",
        Selection::Car(_) => "car",
        Selection::Parked(_) => "parked_car",
        Selection::Bot(_) => "bot",
        Selection::Train(_) => "train",
        Selection::Metro(_) => "metro_train",
        Selection::Unit(_) => "unit",
        Selection::Ship(_) => "ship",
        Selection::Drone(_) => "drone",
        Selection::Box(_) => "box",
        Selection::Machine(_) => "machine",
        Selection::Boat(_) => "boat",
        Selection::FoodTruck(_) => "food_truck",
        Selection::Rv(_) => "rv",
    })
}

/// The row of a key or alias.
pub fn kind_named(name: &str) -> Option<&'static SelectKind> {
    KINDS.iter().find(|k| k.key == name || k.aliases.contains(&name))
}

/// Every name a command may use, for error texts.
pub fn names() -> String {
    KINDS.iter().map(|k| k.key).collect::<Vec<_>>().join(", ")
}

/// The thing of kind `kind` (a key or alias) with id `v`, if it is in the
/// city now. A bare id under `citizen` may also name a car (as `follow`
/// always took it).
pub fn parse(sim: &Sim, depth: Depth, kind: &str, v: &Value) -> Result<Selection, String> {
    let w = &sim.world;
    let row = kind_named(kind).ok_or_else(|| format!("unknown kind {kind:?}; one of {}", names()))?;
    let gone = |what: &str| format!("no such {what}");
    Ok(match row.key {
        "toll" => Selection::Toll(super::tolls::toll_id(w, v)?),
        "road" => Selection::Road(super::road::road_id(w, v, depth)?),
        "citizen" => {
            let cid: nd_sim::CitizenId = key_from(v)?;
            if w.citizens.contains_key(cid) {
                Selection::Citizen(cid)
            } else {
                let car: nd_sim::CarId = key_from(v)?;
                if !w.traffic.cars.contains_key(car) {
                    return Err(gone("citizen"));
                }
                Selection::Car(car)
            }
        }
        "building" => {
            let id = key_from(v)?;
            w.buildings.contains_key(id).then_some(Selection::Building(id)).ok_or_else(|| gone("building"))?
        }
        "car" => {
            let id = key_from(v)?;
            w.traffic.cars.contains_key(id).then_some(Selection::Car(id)).ok_or_else(|| gone("car"))?
        }
        "parked_car" => {
            let id = key_from(v)?;
            w.vehicles.cars.get(id).is_some_and(|c| c.spot().is_some()).then_some(Selection::Parked(id)).ok_or_else(|| gone("parked vehicle"))?
        }
        "bot" => {
            let id = key_from(v)?;
            w.bots.bots.contains_key(id).then_some(Selection::Bot(id)).ok_or_else(|| gone("delivery bot"))?
        }
        "train" => {
            let id = key_from(v)?;
            w.rail.trains.contains_key(id).then_some(Selection::Train(id)).ok_or_else(|| gone("train"))?
        }
        "metro_train" => {
            let id = key_from(v)?;
            w.subway.trains.contains_key(id).then_some(Selection::Metro(id)).ok_or_else(|| gone("metro train"))?
        }
        // [fire-scene] An emergency unit (`units` lists them); one in its
        // station is shown as the station (`selection::validated`).
        "unit" => {
            let id = key_from(v)?;
            w.services.units.contains_key(id).then_some(Selection::Unit(id)).ok_or_else(|| gone("unit"))?
        }
        // [ferry-routes] A ferry or freighter (`landscape` lists the ships).
        "ship" => {
            let id = key_from(v)?;
            w.ports.ships.contains_key(id).then_some(Selection::Ship(id)).ok_or_else(|| gone("ship"))?
        }
        // [feat/pt-ux] A drone taxi or helicopter (`air` lists them).
        "drone" => {
            let id = key_from(v)?;
            w.air.drones.contains_key(id).then_some(Selection::Drone(id)).ok_or_else(|| gone("drone"))?
        }
        // [K34] A shipping container by its id or number.
        "box" => Selection::Box(super::containers::box_id(w, v)?),
        // [r34-builders] A site machine: `crane:<site id>`,
        // `excavator:<job>:<n>`, `cleanup:<job>`.
        "machine" => Selection::Machine(crate::machine_select::from_key(w, v.as_str().ok_or("machine: a string")?)?),
        // [r18-water] A resident's private boat, by its id (`boats`).
        "boat" => {
            let id = key_from(v)?;
            w.boats.boats.contains_key(id).then_some(Selection::Boat(id)).ok_or_else(|| gone("boat"))?
        }
        // [r14-foodtrucks] A food truck, by its id (`food_trucks`).
        "food_truck" => {
            let id = key_from(v)?;
            w.food_trucks.trucks.contains_key(id).then_some(Selection::FoodTruck(id)).ok_or_else(|| gone("food truck"))?
        }
        // [feat/pt-ux] A camper or van at the kerb (`society`'s `rv_list`).
        "rv" => {
            let seed = v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).ok_or("rv: an id (a number)")?;
            w.society.homeless.rv(seed).is_some().then_some(Selection::Rv(seed)).ok_or_else(|| gone("camper or van"))?
        }
        other => unreachable!("kind {other} has a row but no parser"),
    })
}

/// The first kind a command names (`{citizen: id}`, `{metro: id}`, ...),
/// with the field name it used; `None` when it names none.
pub fn from_cmd(sim: &Sim, depth: Depth, cmd: &Value) -> Option<(&'static str, Result<Selection, String>)> {
    KINDS.iter().flat_map(|k| std::iter::once(&k.key).chain(k.aliases.iter())).find_map(|name| field(cmd, name).map(|v| (*name, parse(sim, depth, name, v))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key a reply reports is a row, and every row's key comes back
    /// from `key_of` for some selection: no kind is reported that no
    /// command accepts ("parked_car", "metro_train" were).
    #[test]
    fn every_reported_key_is_accepted_back() {
        let sels = [
            Selection::Toll(1),
            Selection::Road(nd_sim::SegmentId(0)),
            Selection::Citizen(Default::default()),
            Selection::Building(Default::default()),
            Selection::Car(Default::default()),
            Selection::Parked(Default::default()),
            Selection::Bot(Default::default()),
            Selection::Train(Default::default()),
            Selection::Metro(Default::default()),
            Selection::Unit(Default::default()),
            Selection::Ship(Default::default()),
            Selection::Drone(Default::default()),
            Selection::Box(Default::default()),
            Selection::Boat(Default::default()),
            Selection::FoodTruck(Default::default()),
            Selection::Rv(0),
        ];
        for s in sels {
            let k = key_of(s).unwrap();
            assert!(kind_named(k).is_some_and(|r| r.key == k), "{k}");
        }
        let mut seen = std::collections::HashSet::new();
        for k in KINDS {
            for n in std::iter::once(&k.key).chain(k.aliases.iter()) {
                assert!(seen.insert(*n), "{n} named twice");
            }
        }
    }
}
