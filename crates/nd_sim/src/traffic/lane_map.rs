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
    /// Which of the pieces between the same two ends (0 for the only one):
    /// two pieces can join the same two junctions.
    pub piece: u8,
    /// The junction the lane runs into, as a driver meets it (`EndJunction`):
    /// a time learned there is not kept once its arms or lights change.
    pub end: EndJunction,
}

/// The junction at a street lane's end as its learned time knows it: how
/// many arms it has, whether it has signals, and the lane's part there
/// (main road, give way, stop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EndJunction {
    pub arms: u8,
    pub signals: bool,
    pub control: u8,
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
        // Pieces joining the same two ends, numbered by their way and id.
        let ends = |a: (i32, i32), b: (i32, i32)| if a <= b { (a, b) } else { (b, a) };
        let mut twins: HashMap<((i32, i32), (i32, i32)), Vec<(u64, u32)>> = HashMap::new();
        for (i, s) in roads.segments.iter().enumerate().filter(|(_, s)| s.alive) {
            twins.entry(ends(cm(roads.node(s.a).pos), cm(roads.node(s.b).pos))).or_default().push((s.way.unwrap_or(0), i as u32));
        }
        for v in twins.values_mut() {
            v.sort_unstable();
        }
        let road = |l: LaneId| -> Option<RoadLaneWay> {
            let lane = self.lanes.get(l as usize)?;
            let LaneKind::Road { segment, forward, index } = lane.kind else { return None };
            let s = roads.segments.get(segment.0 as usize)?;
            let (a, b) = (cm(roads.node(s.a).pos), cm(roads.node(s.b).pos));
            let (from, to, lanes) = if forward { (a, b, s.lanes_fwd) } else { (b, a, s.lanes_bwd) };
            let piece = twins.get(&ends(a, b)).and_then(|v| v.iter().position(|&(_, i)| i == segment.0)).unwrap_or(0) as u8;
            let inter = self.node_intersection.get(lane.end_node.0 as usize).and_then(|&i| self.intersections.get(i));
            let end = EndJunction { arms: inter.map_or(0, |i| i.approaches.min(255) as u8), signals: inter.is_some_and(|i| i.signalized), control: self.control_of(lane) as u8 };
            Some(RoadLaneWay { from, to, lanes, index, piece, end })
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

    /// [r33-traffic] Two pieces joining the same two junctions are two
    /// roads, each lane its own key; and a junction that gains an arm is a
    /// new junction for the lanes running into it (their learned times
    /// were for the old one), not for the lanes running away from it.
    #[test]
    fn twin_pieces_and_changed_junctions_get_their_own_keys() {
        use crate::roads::SegmentId;
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 1, 1);
        roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 0.0)], 1, 1);
        let mut t = crate::traffic::Traffic::default();
        t.rebuild(&roads);
        let before = t.net.lane_ways(&roads);
        let distinct = |w: &[LaneWay]| w.iter().collect::<std::collections::HashSet<_>>().len();
        assert_eq!(distinct(&before), before.len(), "one key per lane");
        // A third arm at (0, 0): the T becomes a crossroads.
        roads.add_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 200.0)], 1, 1);
        t.rebuild(&roads);
        let after = t.net.lane_ways(&roads);
        let into_cross = |w: &LaneWay| matches!(w, LaneWay::Road(r) if r.to == (0, 0));
        let away_west = |w: &LaneWay| matches!(w, LaneWay::Road(r) if r.from == (0, 0) && r.to == (-20000, 0));
        let gone: Vec<_> = before.iter().filter(|w| into_cross(w)).filter(|w| !after.contains(w)).collect();
        assert_eq!(gone.len(), before.iter().filter(|w| into_cross(w)).count(), "every lane into the changed junction is new: {gone:?}");
        assert!(before.iter().filter(|w| away_west(w)).all(|w| after.contains(w)), "the lane away from it, to a dead end, is the same lane");
        // A twin of the west piece, between the same two ends.
        let west = roads.segments.iter().position(|s| s.alive && roads.node(s.a).pos.x.min(roads.node(s.b).pos.x) < -100.0).expect("the west piece");
        let mut twin = roads.segments[west].clone();
        twin.way = Some(9_999);
        let id = SegmentId(roads.segments.len() as u32);
        let (a, b) = (twin.a, twin.b);
        roads.segments.push(twin);
        roads.nodes[a.0 as usize].segments.push(id);
        roads.nodes[b.0 as usize].segments.push(id);
        t.rebuild(&roads);
        let twins = t.net.lane_ways(&roads);
        let on = |seg: u32| twins.iter().zip(&t.net.lanes).filter(|(_, l)| matches!(l.kind, LaneKind::Road { segment, .. } if segment.0 == seg)).map(|(w, _)| *w).collect::<Vec<_>>();
        let (one, two) = (on(west as u32), on(id.0));
        assert!(!one.is_empty() && !two.is_empty(), "both pieces have lanes");
        assert!(one.iter().all(|w| !two.contains(w)), "the twins' lanes keep apart: {one:?} {two:?}");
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
