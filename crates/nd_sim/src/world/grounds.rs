//! [park-paths] Player paths joined to the walkways of parks and other
//! public grounds (Cities: Skylines style). Every park, and the grounds of
//! a stadium, a monument's plaza, a school's campus and a railway station,
//! shows gates on its edge (`walk::edge_gates`) where the Path tool snaps.
//! A path whose end is put on one is joined there: the park lays a walkway
//! out to meet it (`park::plan_parks_with`) and the walk graph gets an
//! edge from the path's end to the grounds (`WalkGraph::add_grounds`).
//! The path stays the player's gesture; only the join is remembered here.
//!
//! When the grounds go (rezoned, bulldozed, the lot re-cut away) the join
//! has nothing to hold: the path is cut back to its last point before the
//! vanished end, or removed when nothing would be left, and a
//! `SimEvent::PathTrimmed` tells the player. No walk edge is left dangling.

use super::World;
use crate::events::SimEvent;
use crate::plan::{Gesture, GestureId};
use crate::roads::RoadKind;
use crate::walk::{edge_gates, Grounds, GroundsJunction, GroundsKind};
use crate::zoning::{LandUse, LotId};
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// A path end this close to a snap point when its project is implemented
/// is joined there.
pub const LINK_SNAP: f32 = 1.0;

/// One end of a player path joined to public grounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathLink {
    pub gesture: GestureId,
    /// Where the end is (the gesture's first or last control point).
    pub pos: Vec2,
    pub kind: GroundsKind,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PathLinks {
    pub links: Vec<PathLink>,
    /// Joins whose grounds went at the last walk rebuild: cut back at the
    /// next settle.
    #[serde(skip)]
    pub vanished: Vec<PathLink>,
    #[serde(skip)]
    settling: bool,
}

/// The first and last control point of a built path gesture.
fn path_ends(g: &Gesture) -> Option<[Vec2; 2]> {
    match g {
        Gesture::Road { points, kind: RoadKind::Path, .. } if points.len() >= 2 => Some([points[0], points[points.len() - 1]]),
        _ => None,
    }
}

impl World {
    /// Every piece of public ground a path may be joined to.
    pub fn grounds(&self) -> Vec<Grounds> {
        let mut out = Vec::new();
        // A gate that lands on more park leads nowhere new.
        let parks: Vec<&[Vec2]> = self.lots.values().filter(|l| l.land_use == LandUse::Park && l.park.is_some()).map(|l| l.polygon.as_slice()).collect();
        for (lid, lot) in self.lots.iter() {
            if lot.polygon.len() < 3 {
                continue;
            }
            let kind = if lot.land_use == LandUse::Park && lot.park.is_some() {
                // [waterfront] a public beach is grounds of its own kind
                Some(if lot.shore.beach { GroundsKind::Beach } else { GroundsKind::Park })
            } else {
                lot.building.and_then(|b| self.buildings.get(b)).filter(|b| b.lot == lid).and_then(|b| {
                    use crate::services::ServiceKind;
                    match (b.service.map(|s| s.kind), b.rail.as_ref().map(|r| r.kind)) {
                        (Some(ServiceKind::Stadium), _) => Some(GroundsKind::Stadium),
                        (Some(ServiceKind::Monument), _) => Some(GroundsKind::Plaza),
                        (Some(ServiceKind::School), _) => Some(GroundsKind::Campus),
                        // [megacorp] A university's quad, and its sports centre's field.
                        (Some(ServiceKind::University), _) => Some(GroundsKind::Campus),
                        // [attractions] A landmark's walked grounds, or its forecourt.
                        (Some(k), _) if k.has_grounds() => Some(GroundsKind::Attraction),
                        (Some(k), _) if k.is_landmark() => Some(GroundsKind::Plaza),
                        _ if b.annex == Some(crate::corp::Annex::Sports) => Some(GroundsKind::Stadium),
                        (_, Some(crate::rail::RailFacility::Station | crate::rail::RailFacility::Central)) => Some(GroundsKind::Station),
                        _ => None,
                    }
                })
            };
            let Some(kind) = kind else { continue };
            let skip: &[usize] = lot.park.as_ref().map_or(&[], |p| p.shared_edges.as_slice());
            let gates = edge_gates(&lot.polygon, skip).into_iter().filter(|q| !self.landscape.is_water(*q) && !parks.iter().any(|p| crate::geom::point_in_polygon(*q, p))).collect();
            out.push(Grounds { kind, lot: Some(lid), outline: lot.polygon.clone(), gates });
        }
        out
    }

    /// The Path tool's snap points onto grounds, joined or free.
    pub fn grounds_junctions(&self) -> &[GroundsJunction] {
        &self.walk.junctions
    }

    /// The snap point nearest `p` within `r`.
    pub fn grounds_junction_near(&self, p: Vec2, r: f32) -> Option<&GroundsJunction> {
        self.walk.junction_near(p, r)
    }

    /// [r38-edit] What the walk graph is laid from, brought up to the roads
    /// and lots: the paths joined to grounds, and every park's plan.
    pub(super) fn plan_walk_grounds(&mut self) {
        self.note_path_links();
        self.plan_park_grounds();
    }

    /// Before the parks are planned: joins whose path was moved or removed
    /// are dropped, and path ends now built on a snap point (as shown when
    /// the path was drawn) are joined.
    pub(super) fn note_path_links(&mut self) {
        let master = &self.master;
        self.path_links.links.retain(|l| master.gestures.get(&l.gesture).and_then(path_ends).is_some_and(|e| e.iter().any(|p| p.distance(l.pos) < 0.05)));
        let mut new: Vec<PathLink> = Vec::new();
        for (id, g) in &self.master.gestures {
            let Some(ends) = path_ends(g) else { continue };
            for p in ends {
                if self.path_links.links.iter().chain(&new).any(|l| l.gesture == *id && l.pos.distance(p) < 0.05) {
                    continue;
                }
                if let Some(j) = self.walk.junctions.iter().filter(|j| j.pos.distance(p) <= LINK_SNAP).min_by(|a, b| a.pos.distance(p).total_cmp(&b.pos.distance(p))) {
                    new.push(PathLink { gesture: *id, pos: p, kind: j.kind });
                }
            }
        }
        self.path_links.links.extend(new);
    }

    /// The walk graph from the roads and lots, the crossing upgrades on it,
    /// and the joined paths; joins with no grounds left are set aside for
    /// `settle_path_links`.
    pub(super) fn build_walk_graph(&mut self) {
        let laid = crate::prof!("wg.build", self.lay_walk_graph());
        self.finish_walk_graph(laid);
    }

    /// [r38-edit] The walk graph of the roads and lots as they are, before
    /// what stands on it (`finish_walk_graph`). It only reads the city.
    pub(super) fn lay_walk_graph(&self) -> crate::walk::WalkGraph {
        Self::walk_graph_of(&self.roads, &self.lots, &self.land_value, &self.crosswalks.placed, self.walk.version + 1)
    }

    /// `lay_walk_graph` of these parts of the city.
    pub(super) fn walk_graph_of(roads: &crate::roads::RoadNetwork, lots: &slotmap::SlotMap<LotId, crate::zoning::Lot>, land_value: &crate::land_value::LandValue, placed: &[crate::junctions::PlacedCrossing], version: u64) -> crate::walk::WalkGraph {
        // [r27-crossings] Mid-block zebras only where the player placed them.
        let zebras = crate::walk::placed_crossings(roads, placed);
        crate::walk::WalkGraph::build(roads, lots, land_value, version, &zebras)
    }

    /// [r38-edit] The second half of `build_walk_graph`: `laid` becomes the
    /// city's, with the crossings' upgrades, the grounds and the joined
    /// paths on it, and whoever was on a way gone now is sent on.
    pub(super) fn finish_walk_graph(&mut self, laid: crate::walk::WalkGraph) {
        crate::prof_scope!("finish_walk_graph");
        // [r26-movebugs] (PT31-22) The graph as it was, to find who was
        // walking a way that is gone now.
        let old = std::mem::replace(&mut self.walk, laid);
        // [r4-edge-bridges] Footbridges follow their junction (moved, or its
        // legs edited) onto its crossings as laid now.
        crate::prof!("wg.fit_rules", self.fit_crossing_rules());
        crate::prof!("wg.upgrades", self.walk.apply_upgrades(&self.crosswalks.rules, &self.roads));
        // [r4-crossings] Crossings beside a footbridge or an underpass cost
        // more, so walkers go over or under.
        crate::prof!("wg.near_bridges", self.walk.mark_near_bridges(&self.roads));
        let grounds = crate::prof!("wg.grounds", self.grounds());
        let links: Vec<Vec2> = self.path_links.links.iter().map(|l| l.pos).collect();
        let joined = crate::prof!("wg.add_grounds", self.walk.add_grounds(&self.roads, &grounds, &links));
        // [pt-walk] The graph is complete: label its components.
        crate::prof!("wg.components", self.walk.compute_components());
        crate::prof!("wg.floors", self.lay_bridge_floors());
        self.refresh_closed_grounds();
        // [r26-movebugs] (PT31-22) Walkers and riders on a way closed to
        // them now (a tunnel set to Cars only) go on by an open one.
        // [r38-edit] They are looked for beside the networks' relabeling
        // and the packed index their searches go by (each only reads the
        // city).
        let mut nets = std::mem::take(&mut self.walk_networks);
        let this = &*self;
        let (_, (_, off)) = crate::par::beside(
            || this.update_walk_networks(&mut nets),
            || crate::par::beside(|| this.walk.warm_route_index(), || this.walkers_on_closed_ways(&old)),
        );
        self.walk_networks = nets;
        self.connectivity.mark_dirty();
        // [r44-tidy] (Not on a load of today's save: play judged them at the
        // last change of the ways.)
        if !(old.nodes.is_empty() && self.loads_as_saved()) {
            self.reroute_off_closed_ways(&old, off);
        }
        crate::par::drop_aside(old);
        let gone: Vec<PathLink> = self.path_links.links.iter().zip(&joined).filter(|(_, ok)| !**ok).map(|(l, _)| l.clone()).collect();
        for l in gone {
            if !self.path_links.vanished.contains(&l) {
                self.path_links.vanished.push(l);
            }
        }
    }

    /// [under-construction] The lots whose park walkways and grounds gates
    /// are shut because their building is not open yet (a park still being
    /// laid out, a stadium going up, anything coming down). A scan of the
    /// buildings, run every tick: sites are few and the check is two
    /// fields, so the walk graph never lags the building it belongs to.
    pub fn refresh_closed_grounds(&mut self) {
        let mut closed: Vec<LotId> = Vec::new();
        for b in self.buildings.values().filter(|b| !b.operating()) {
            closed.push(b.lot);
            closed.extend(b.plot.extra_lots.iter().copied());
        }
        closed.sort_unstable();
        closed.dedup();
        if closed != self.walk.closed {
            self.walk.closed = closed;
        }
    }

    /// Cut back every path whose grounds went: the vanished end's control
    /// point is dropped (the path now ends at the one before), or the path
    /// is removed when fewer than two points would be left. Then one
    /// rebuild, so no walk edge points at grounds that are not there.
    /// Whether it did: the roads were laid again.
    pub fn settle_path_links(&mut self) -> bool {
        if self.path_links.vanished.is_empty() || self.path_links.settling {
            return false;
        }
        let gone = std::mem::take(&mut self.path_links.vanished);
        self.path_links.links.retain(|l| !gone.contains(l));
        let mut ids: Vec<GestureId> = gone.iter().map(|l| l.gesture).collect();
        ids.sort();
        ids.dedup();
        let mut changed = false;
        for id in ids {
            let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only }) = self.master.gestures.get(&id).cloned() else { continue };
            if kind != RoadKind::Path || points.len() < 2 {
                continue;
            }
            let ends: Vec<&PathLink> = gone.iter().filter(|l| l.gesture == id).collect();
            let n = points.len();
            let drop_first = ends.iter().any(|l| l.pos.distance(points[0]) < 0.05);
            let drop_last = ends.iter().any(|l| l.pos.distance(points[n - 1]) < 0.05);
            if !drop_first && !drop_last {
                continue;
            }
            let lo = usize::from(drop_first);
            let hi = n - usize::from(drop_last);
            let what = gone.iter().find(|l| l.gesture == id).map_or(GroundsKind::Park, |l| l.kind);
            changed = true;
            if hi <= lo + 1 {
                self.master.gestures.remove(&id);
                self.path_links.links.retain(|l| l.gesture != id);
                self.events.push(SimEvent::PathTrimmed { gesture: id, removed: true, grounds: what });
            } else {
                let pts = points[lo..hi].to_vec();
                let elevation = if elevation.is_empty() { elevation } else { elevation.iter().copied().skip(lo).take(hi - lo).collect() };
                self.master.gestures.insert(id, Gesture::Road { points: pts, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only });
                self.events.push(SimEvent::PathTrimmed { gesture: id, removed: false, grounds: what });
            }
        }
        if changed {
            self.path_links.settling = true;
            self.rebuild_from_master();
            self.path_links.settling = false;
        }
        changed
    }
}
