//! Drawing a road: the one sequence from the points a player (the Road
//! tool) or a script (the remote API) put down to the road added to the
//! project. A path at grade across the highway goes over it on a deck, one
//! at the tunnel level comes up at its free ends; a straight street's sharp
//! bends are rounded; a curve is sampled as it is laid; then the rules
//! (`roads/rules.rs`) refuse it or warn. The hologram shows what this
//! returns, so the preview, the tool and the API draw the same road.

use super::*;
use crate::bridges::{BridgeKind, BridgeOffer, Crossing, WorksCost};
use crate::roads::{WaySpec, TUNNEL_LEVEL};

/// What is asked to be drawn: the points as put down (already snapped onto
/// the roads they join), with how to lay them.
#[derive(Clone, Debug)]
pub struct DrawRequest {
    pub points: Vec<Vec2>,
    /// One level per point (missing ones at grade).
    pub levels: Vec<f32>,
    /// Per point: it was snapped onto another road. Such a point is never
    /// rounded off, and a path's snapped end keeps its level (it joins that
    /// way there). Ignored unless there is one per point.
    pub snapped: Vec<bool>,
    pub kind: RoadKind,
    pub lanes_fwd: u8,
    pub lanes_bwd: u8,
    /// The road's use (`Gesture::Road::car_only`).
    pub car_only: Option<bool>,
    /// Laid as a curve through the points (a circle too).
    pub curved: bool,
    /// Keep a straight street's sharp bends as drawn (the Road tool's Hard
    /// corners; otherwise they are rounded, Harvey's flag 32).
    pub hard_corners: bool,
    /// Laid exactly as found (the way up the hill or the tunnel the Road
    /// pane offered): its hairpins are not rounded off.
    pub as_found: bool,
    /// A path at grade crossing the highway goes over it on a footbridge
    /// deck (false keeps it at grade).
    pub over_highway: bool,
    /// [r42-bridges] The bridge it crosses water on, as the player picked
    /// it. None: not picked, and a way that crosses water is refused with
    /// what fits and what each costs.
    pub bridge: Option<BridgeKind>,
}

impl DrawRequest {
    /// A request for `points` at `levels` of `kind`; streets get their
    /// lanes and use, the other kinds none. Corners rounded, paths over the
    /// highway, nothing snapped.
    pub fn new(points: Vec<Vec2>, levels: Vec<f32>, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, car_only: Option<bool>) -> Self {
        let street = kind == RoadKind::Street;
        // [r41-rail] A railway's lanes are its tracks: one each way on a
        // double-track line, none on a single track.
        let double = kind == RoadKind::Rail && lanes_fwd > 0 && lanes_bwd > 0;
        let (lanes_fwd, lanes_bwd) = if street { (lanes_fwd, lanes_bwd) } else if double { (1, 1) } else { (0, 0) };
        DrawRequest {
            points,
            levels,
            snapped: Vec::new(),
            kind,
            lanes_fwd,
            lanes_bwd,
            car_only: if street { car_only } else { None },
            curved: false,
            hard_corners: false,
            as_found: false,
            over_highway: true,
            bridge: None,
        }
    }

    pub fn spec(&self) -> WaySpec {
        WaySpec::new(self.kind, self.lanes_fwd, self.lanes_bwd, self.car_only)
    }

    fn snapped_at(&self, i: usize) -> bool {
        self.snapped.len() == self.points.len() && self.snapped.get(i).copied().unwrap_or(false)
    }
}

/// How a path drawn across the highway or at the tunnel level was laid.
#[derive(Clone, Debug, PartialEq)]
pub enum PathLevel {
    /// Over the highway on a footbridge deck this many metres up, a ramp
    /// each side.
    OverHighway { deck: f32 },
    /// Left at grade under the highway, with why no deck fits.
    UnderHighway(String),
    /// At the tunnel level, its free ends brought up to the ground on
    /// ramps (portals).
    Portals,
}

/// The road `World::plan_road` lays for a request.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedRoad {
    /// What goes into the project (`World::add_gesture`).
    pub gesture: Gesture,
    /// Its line as laid (a curve sampled) with a level per point: what the
    /// rules judged and the hologram draws.
    pub built: Vec<Vec2>,
    pub built_levels: Vec<f32>,
    /// The grade, crossing and pocket warnings (a curve's sharp-turn ones
    /// left out: it bends through its points).
    pub warnings: Vec<String>,
    /// A path taken over the highway or brought up at its ends.
    pub path: Option<PathLevel>,
    /// [r42-bridges] Where it crosses water on a bridge to be built, bank to
    /// bank.
    pub crossings: Vec<Crossing>,
    /// Every kind of bridge for those crossings: its price, or why it does
    /// not fit. Empty when it crosses none.
    pub offers: Vec<BridgeOffer>,
    /// The bridge picked for it.
    pub bridge: Option<BridgeKind>,
    /// What it costs to build (with the cheapest bridge while none is
    /// picked).
    pub cost: WorksCost,
}

impl PlannedRoad {
    /// The control points and their levels (a level each, at grade too).
    pub fn points_levels(&self) -> (Vec<Vec2>, Vec<f32>) {
        match &self.gesture {
            Gesture::Road { points, elevation, .. } => (points.clone(), (0..points.len()).map(|i| elevation.get(i).copied().unwrap_or(0.0)).collect()),
            _ => (Vec::new(), Vec::new()),
        }
    }
}

/// A road the rules refuse: why, and the road as it would have been laid
/// (the hologram still draws it, in red where it fails).
#[derive(Clone, Debug, PartialEq)]
pub struct RoadRefusal {
    pub why: String,
    /// [r42-bridges] Where on the map the trouble is, when it has a place:
    /// the end over the water, where a tunnel breaks out, the crossing.
    pub at: Option<Vec2>,
    /// [r42-bridges] It only wants its bridge picked.
    pub wants_bridge: bool,
    pub road: PlannedRoad,
}

impl World {
    /// [r30-roads] Lay out the road asked for, as the project will hold it,
    /// or say why it cannot be built. Nothing is changed: the caller adds
    /// `gesture` to the project.
    pub fn plan_road(&self, req: &DrawRequest) -> Result<PlannedRoad, RoadRefusal> {
        self.plan_road_laid(req).0
    }

    /// [r30-roads] `plan_road` and the road laid into the city as it
    /// stands (`lay_preview` of its line as laid): what the hologram draws.
    /// The pocket warnings are judged on that network, so one copy of the
    /// city's roads serves the rules and the hologram.
    pub fn plan_road_laid(&self, req: &DrawRequest) -> (Result<PlannedRoad, RoadRefusal>, super::lay::LaidPreview) {
        let kind = req.kind;
        let n = req.points.len();
        let mut points = req.points.clone();
        let mut levels: Vec<f32> = (0..n).map(|i| req.levels.get(i).copied().unwrap_or(0.0)).collect();
        // [r18-bikes] (flags 1, 2) A path at grade across the highway goes
        // over it on a footbridge deck with ramps; one at the tunnel level
        // keeps its free ends at grade with a ramp down to the bore. [RA3]
        // Not for a curve: the deck would sit on the straight control line.
        let mut path = None;
        if kind == RoadKind::Path && !req.curved && n >= 2 {
            if levels.iter().all(|l| *l == 0.0) {
                if req.over_highway {
                    match self.path_over_highways(&points, &levels) {
                        Ok(Some(over)) if self.road_refusal(&over.points, &over.levels, WaySpec::new(kind, 0, 0, None)).is_none() => {
                            path = Some(PathLevel::OverHighway { deck: over.deck });
                            points = over.points;
                            levels = over.levels;
                        }
                        Err(why) => path = Some(PathLevel::UnderHighway(why)),
                        _ => {}
                    }
                }
            } else if levels.iter().all(|l| *l <= TUNNEL_LEVEL) {
                // [RA2] An end snapped onto another road (a tunnel it
                // continues) keeps its level; only free ends ramp up.
                let (p, l) = crate::world::path_over::tunnel_with_portals_keeping(&points, &levels, [!req.snapped_at(0), !req.snapped_at(n - 1)]);
                points = p;
                levels = l;
                path = Some(PathLevel::Portals);
            }
        }
        // [r19-flags] Flag 32: a straight street's sharp bends rounded.
        if kind == RoadKind::Street && !req.curved && !req.hard_corners && !req.as_found && points.len() >= 3 {
            let keep: Vec<bool> = (0..points.len()).map(|i| req.snapped_at(i)).collect();
            let r = crate::plan::fillet_radius(req.spec());
            (points, levels) = crate::plan::fillet_corners(&points, &levels, r, &keep);
        }
        let curved = req.curved && points.len() >= 3;
        let (built, built_levels) = if curved { (crate::plan::sample_curve(&points), crate::plan::sample_curve_levels(&points, &levels)) } else { (points.clone(), levels.clone()) };
        let spec = req.spec();
        let mut warnings = self.road_grade_warnings(&built, &built_levels, spec);
        if req.curved {
            warnings.retain(|m| !m.starts_with("turns "));
        }
        let mut laid = crate::prof!("pr_lay_preview", self.lay_preview(None, &built, &built_levels, spec));
        // [r42-bridges] The bridges it needs, what fits and what it costs.
        let new = GestureId(u64::MAX);
        crate::prof!("pr_bridges", self.find_spans(&mut laid, new, req.bridge));
        // A tunnel that breaks out of the water is told so, not offered
        // bridges for the stretch it comes up in.
        let tunnel = self.tunnel_refusal(&laid.roads, |w| w == Some(new.0));
        if tunnel.is_some() {
            laid.spans.clear();
        }
        let spans: Vec<&crate::bridges::BridgeSpan> = laid.spans.iter().collect();
        let crossings: Vec<Crossing> = self.to_bridge(&spans);
        let cost = self.road_works_cost(&(built.clone(), built_levels.clone(), spec), &spans, &[]);
        let nodes: Vec<crate::roads::NodeId> = laid.ways.iter().flat_map(|w| w.pieces.iter()).filter_map(|&p| laid.roads.try_segment(p)).flat_map(|s| [s.a, s.b]).collect();
        let water = tunnel.or_else(|| self.water_end_refusal(&laid.roads, nodes.into_iter())).or_else(|| crate::prof!("pr_standing", self.spoils_standing(&laid, new)));
        let bridge = Self::bridge_refusal(&crossings, req.bridge);
        warnings.extend(self.tube_warning(&built, &built_levels));
        warnings.extend(self.traps_made_in(&laid.roads, spec).iter().map(crate::roads::trap_warning));
        // [r42-hkbugs] (B5) A street that goes down into a tunnel keeps the
        // use it reads now (`WayProfile::road_use`): with none set a bore has
        // no walkways, though its card said Mixed, until the player set the
        // use it already showed. (Tunnels already built stay as they are.)
        let bored = kind == RoadKind::Street && built_levels.iter().any(|l| *l <= TUNNEL_LEVEL);
        let car_only = req.car_only.or_else(|| bored.then(|| spec.road_use() == crate::roads::RoadUse::CarOnly));
        let spec = WaySpec { car_only, ..spec };
        let elevation = if levels.iter().any(|l| *l != 0.0) { levels } else { Vec::new() };
        let gesture = Gesture::Road { points, lanes_fwd: req.lanes_fwd, lanes_bwd: req.lanes_bwd, curved, kind, elevation, car_only };
        let offers = crate::bridges::offers_over(&crossings);
        let road = PlannedRoad { gesture, built, built_levels, warnings, path, crossings, offers, bridge: req.bridge, cost };
        // The bridge last: it is picked once the way itself can be laid.
        let placed = |(why, at): (String, Vec2)| (why, Some(at), false);
        let wants = req.bridge.is_none();
        let refusal = water
            .map(placed)
            .or_else(|| self.road_refusal(&road.built, &road.built_levels, spec).map(|why| (why, None, false)))
            .or_else(|| bridge.map(|(why, at)| (why, Some(at), wants)));
        let out = match refusal {
            Some((why, at, wants_bridge)) => Err(RoadRefusal { why, at, wants_bridge, road }),
            None => Ok(road),
        };
        (out, laid)
    }
}
