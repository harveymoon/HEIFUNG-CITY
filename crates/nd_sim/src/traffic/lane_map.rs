//! [r32-ids] (refactor Step 6.2, #16) Caches that hold lane ids, bound to
//! the lane network they were built on.
//!
//! A lane id is an index into `LaneNetwork::lanes`, and a rebuild numbers
//! the lanes afresh (`LaneNetwork::version` goes up), so an id kept from
//! before names some other lane, or none. Every cache that holds lane ids
//! across ticks goes through [`NetBound`] (a map keyed by lane id is a
//! [`LaneMap`]): read against the network it was not built on, it gives
//! nothing back, and written to, it forgets what it held first. A stale
//! lane id can never be read after a rebuild.
//!
//! What should outlive a rebuild (a lane's learned travel time) is carried
//! over by the lane's lasting identity, never by its id: see
//! `World::carry_lane_times` (`world/cars/eta.rs`).

use super::{LaneId, LaneKind, LaneNetwork};
use crate::roads::RoadNetwork;
use glam::Vec2;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, HashMap};

/// A value holding lane ids of one lane network (`LaneNetwork::version`).
///
/// Unbound (`version` `None`: new, or just loaded, since the version is not
/// saved) it takes the first network it meets as its own: a loaded game's
/// lanes are laid again from the same roads it was saved with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetBound<T> {
    version: Option<u64>,
    value: T,
}

/// A cache keyed by lane id, valid only for the network it was built on.
pub type LaneMap<T> = NetBound<BTreeMap<LaneId, T>>;

impl<T: Default> NetBound<T> {
    /// The value, if it was built on `net` (or is unbound).
    pub fn get(&self, net: &LaneNetwork) -> Option<&T> {
        self.is_for(net).then_some(&self.value)
    }

    /// Was this built on `net` (or is it unbound)?
    pub fn is_for(&self, net: &LaneNetwork) -> bool {
        self.version.is_none_or(|v| v == net.version)
    }

    /// The value for `net` to read and write: bound to `net`, and emptied
    /// first when it was built on another network.
    pub fn for_net(&mut self, net: &LaneNetwork) -> &mut T {
        if !self.is_for(net) {
            self.value = T::default();
        }
        self.version = Some(net.version);
        &mut self.value
    }

    /// Bind to `net`, handing what was held (built on another network, or
    /// unbound) to `carry` to make the value for `net`. `None` when it was
    /// already bound to `net` (nothing to do).
    pub fn rebind(&mut self, net: &LaneNetwork, carry: impl FnOnce(T) -> T) -> Option<()> {
        if self.version == Some(net.version) {
            return None;
        }
        let old = std::mem::take(&mut self.value);
        self.value = carry(old);
        self.version = Some(net.version);
        Some(())
    }

    /// The network version this was built on (`None`: unbound).
    pub fn version(&self) -> Option<u64> {
        self.version
    }
}

impl<T> LaneMap<T> {
    /// What is kept for `lane` of `net` (nothing when the map was built on
    /// another network).
    pub fn lane(&self, net: &LaneNetwork, lane: LaneId) -> Option<&T> {
        if self.version.is_some_and(|v| v != net.version) {
            return None;
        }
        self.value.get(&lane)
    }
}

/// Saved as the bare value (the version is not saved; see [`NetBound`]).
impl<T: Serialize> Serialize for NetBound<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(s)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NetBound<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::deserialize(d).map(|value| NetBound { version: None, value })
    }
}

/// A point to the centimetre.
fn cm(p: Vec2) -> (i32, i32) {
    ((p.x * 100.0).round() as i32, (p.y * 100.0).round() as i32)
}

/// [r32-ids] (#16) A street lane as it lasts across rebuilds: its street
/// piece (the two ends, in the way the lane runs), how many lanes the piece
/// has that way and which of them it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoadLaneWay {
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub lanes: u8,
    pub index: u8,
}

/// [r32-ids] (#16) A lane as it lasts across rebuilds, whatever its id: a
/// street lane by its piece (`RoadLaneWay`), a turn through a junction by
/// the street lanes it joins. A rebuild that keeps the road keeps the key;
/// a piece split, moved or widened is a new road.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LaneWay {
    Road(RoadLaneWay),
    Turn(RoadLaneWay, RoadLaneWay),
    /// A lane that is neither (a connector without a street lane at an
    /// end): by its own two ends.
    Shape((i32, i32), (i32, i32)),
}

impl LaneNetwork {
    /// Every lane's lasting key (`LaneWay`), by lane id; `roads` are the
    /// roads these lanes were built from.
    pub fn lane_ways(&self, roads: &RoadNetwork) -> Vec<LaneWay> {
        let road = |l: LaneId| -> Option<RoadLaneWay> {
            let LaneKind::Road { segment, forward, index } = self.lanes.get(l as usize)?.kind else { return None };
            let s = roads.segments.get(segment.0 as usize)?;
            let (a, b) = (cm(roads.node(s.a).pos), cm(roads.node(s.b).pos));
            let (from, to, lanes) = if forward { (a, b, s.lanes_fwd) } else { (b, a, s.lanes_bwd) };
            Some(RoadLaneWay { from, to, lanes, index })
        };
        let shape = |l: &super::Lane| {
            let end = |p: Option<&Vec2>| p.map_or((i32::MIN, i32::MIN), |&p| cm(p));
            LaneWay::Shape(end(l.points.first()), end(l.points.last()))
        };
        self.lanes
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let way = match l.kind {
                    LaneKind::Road { .. } => road(i as LaneId).map(LaneWay::Road),
                    LaneKind::Connector { .. } => l.prev.first().and_then(|&p| road(p)).zip(l.next.first().and_then(|&n| road(n))).map(|(a, b)| LaneWay::Turn(a, b)),
                };
                way.unwrap_or_else(|| shape(l))
            })
            .collect()
    }
}

/// [r32-ids] Lane id by lasting key (`LaneNetwork::lane_ways`; the lower
/// id where two lanes share one).
pub fn new_index(ways: &[LaneWay]) -> HashMap<LaneWay, LaneId> {
    let mut by: HashMap<LaneWay, LaneId> = HashMap::with_capacity(ways.len());
    for (i, w) in ways.iter().enumerate() {
        by.entry(*w).or_insert(i as LaneId);
    }
    by
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(version: u64) -> LaneNetwork {
        LaneNetwork { version, ..Default::default() }
    }

    #[test]
    fn a_lane_map_never_reads_across_a_rebuild() {
        let (a, b) = (net(3), net(4));
        let mut m: LaneMap<f32> = LaneMap::default();
        m.for_net(&a).insert(7, 1.5);
        assert_eq!(m.lane(&a, 7), Some(&1.5));
        // The network was rebuilt: lane 7 is some other lane now.
        assert_eq!(m.lane(&b, 7), None);
        assert!(m.get(&b).is_none());
        // Written for the new network, the old ids are gone.
        assert!(m.for_net(&b).is_empty());
        assert_eq!(m.version(), Some(4));
        assert_eq!(m.lane(&a, 7), None);
    }

    #[test]
    fn an_unbound_map_takes_the_first_network_it_meets() {
        let mut m: LaneMap<f32> = ron::from_str("{2: 4.0}").expect("a saved map");
        let n = net(9);
        assert_eq!(m.lane(&n, 2), Some(&4.0));
        m.for_net(&n);
        assert_eq!(m.lane(&n, 2), Some(&4.0), "binding keeps what was loaded");
        assert_eq!(ron::to_string(&m).unwrap(), "{2:4.0}", "saved as the bare map");
    }

    #[test]
    fn rebind_carries_once() {
        let (a, b) = (net(1), net(2));
        let mut m: LaneMap<u8> = LaneMap::default();
        m.for_net(&a).insert(1, 5);
        assert!(m.rebind(&a, |_| unreachable!()).is_none());
        m.rebind(&b, |old| old.into_iter().map(|(k, v)| (k + 10, v)).collect()).expect("carried");
        assert_eq!(m.lane(&b, 11), Some(&5));
    }
}
