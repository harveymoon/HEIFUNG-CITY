//! [r30-roads] Laying a way: the one function from a road of the plan to the
//! pieces of the network (`World::lay_way`). The build (`lay_roads`, every
//! road of the plan in turn) and the previews (`World::lay_preview`: the
//! hologram of the road being drawn and of a project's roads, Bulldoze's
//! hover) both lay through it, so what is shown is what is built.
//!
//! The steps, in order: a line off the map is refused; track is eased into
//! curves; an end at the map edge runs on out of sight; a ramp's ends are
//! eased in beside the highway; the line is broken at every waterline; a
//! way that fronts nothing gets a height sample every so often; the levels
//! follow the points; then it is added to the network, its ends landing on
//! what they were dropped on (`RoadNetwork::end_target`, the one snap rule).

use super::*;
use crate::roads::{RoadKind, RoadNetwork, Ring, WaySpec};

/// One way of the plan as laid.
#[derive(Clone, Debug, PartialEq)]
pub struct LaidWay {
    /// The road it was laid for.
    pub way: GestureId,
    /// Its line and levels as laid, before the network (its ends where they
    /// were drawn: the pieces end where they landed).
    pub points: Vec<Vec2>,
    pub levels: Vec<f32>,
    pub lanes_fwd: u8,
    pub lanes_bwd: u8,
    pub kind: RoadKind,
    pub car_only: Option<bool>,
    /// The pieces laid for it, in order.
    pub pieces: Vec<SegmentId>,
    /// [tools] A raised way, for its columns: key, line with its ends as
    /// the network lays them, levels, deck half width (as laid here; the
    /// callers put in the deck of its pieces once the network is classified,
    /// `pillars::way_decks`).
    pub raised: Option<(u64, Vec<Vec2>, Vec<f32>, f32)>,
}

/// [r30-roads] A road laid on its own into the city as it stands (the
/// preview): the network with it laid, and its ways (one per stretch a
/// ring leaves of it).
#[derive(Clone, Debug, Default)]
pub struct LaidPreview {
    pub roads: RoadNetwork,
    pub ways: Vec<LaidWay>,
    /// [r42-bridges] Its bridges over water (`World::find_spans`).
    pub spans: Vec<crate::bridges::BridgeSpan>,
}

impl LaidPreview {
    /// Each way's line as built: the points laid, the ends moved where the
    /// network put them (on the road they landed on, at its level).
    pub fn lines(&self) -> Vec<(Vec<Vec2>, Vec<f32>)> {
        self.ways
            .iter()
            .filter(|w| !w.pieces.is_empty())
            .map(|w| {
                let (mut pts, mut lv) = (w.points.clone(), w.levels.clone());
                let first = self.roads.segment(w.pieces[0]);
                let last = self.roads.segment(*w.pieces.last().expect("pieces"));
                let (a, z) = (self.roads.node(first.a), self.roads.node(last.b));
                if let (Some(p0), Some(l0)) = (pts.first_mut(), lv.first_mut()) {
                    *p0 = a.pos;
                    *l0 = a.level;
                }
                if let (Some(pn), Some(ln)) = (pts.last_mut(), lv.last_mut()) {
                    *pn = z.pos;
                    *ln = z.level;
                }
                (pts, lv)
            })
            .collect()
    }

    /// Every piece laid, as (from, to) points.
    pub fn pieces(&self) -> Vec<(Vec2, Vec2)> {
        self.ways.iter().flat_map(|w| w.pieces.iter().map(|&s| self.roads.segment_points(s))).collect()
    }
}

/// [r30-roads] A road's preview against what was built for it
/// (`World::preview_vs_build`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewCheck {
    /// The built point furthest from the preview's pieces: how far, where.
    pub built_off: (f32, Vec2),
    /// The previewed point furthest from the built pieces.
    pub shown_off: (f32, Vec2),
    pub built_len: f32,
    pub shown_len: f32,
}

impl PreviewCheck {
    /// The preview is the road built: every piece of each within `tol`
    /// metres of the other (a ring join may sit on the ring's chord or arc).
    pub fn matches(&self, tol: f32) -> bool {
        self.built_off.0 <= tol && self.shown_off.0 <= tol && (self.built_len - self.shown_len).abs() <= tol * 2.0
    }
}

impl World {
    /// [r30-roads] Lay one way of the plan into `roads` (the rings and the
    /// ways laid before it): `drawn` and `levels` are its line as the plan
    /// builds it (a curve sampled, cut by the rings). Err: why it was left
    /// out (`RoadNetwork::faults`). `legacy`: the ways laid by older rules.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn lay_way(&self, roads: &mut RoadNetwork, way: GestureId, drawn: &[Vec2], levels: &[f32], fwd: u8, bwd: u8, kind: RoadKind, car_only: Option<bool>, legacy: Option<&LaidBy>) -> Result<LaidWay, String> {
        // [r25-site2] A road with a point that is not on the map, or one
        // that comes out of easing far off it or with points without
        // number, is left out with a line saying so instead of being laid:
        // laying it never ended (the arctic site hang).
        let what = if kind == RoadKind::Rail { "railway" } else if kind == RoadKind::Path { "path" } else { "road" };
        if let Some(why) = crate::plan::line_fault(drawn) {
            return Err(format!("a {what} was not laid: {why}"));
        }
        let key = crate::pillars::is_raised(levels).then(|| crate::pillars::way_key(drawn, levels));
        // Track is eased into smooth curves and tangential switches.
        let points = crate::prof!("lr_smooth", if kind == RoadKind::Rail { rail::smooth_track(drawn, roads) } else { drawn.to_vec() });
        if let Some(why) = crate::plan::line_fault(&points) {
            return Err(format!("a {what} was not laid: eased into curves, {why}"));
        }
        // An end at the map edge runs on out of sight: a way to elsewhere.
        // [r4-tiles] An end inside a bought tile stays; one at the edge of
        // the land bought runs on.
        let points = crate::prof!("lr_reach", self.landscape.reach_elsewhere(&points));
        // Ramps meet the highway tangentially: a lead point before a merge
        // (after a diverge) brings the last piece alongside. (A
        // roundabout's ring is a one-way street too, but no ramp.)
        let ring = crate::prof!("lr_ring", roads.is_ring_way(&points, fwd, bwd, kind));
        let surface = if kind == RoadKind::Street { self.way_surface(way) } else { crate::roads::WaySurface::Paved };
        let profile = WaySpec { kind, lanes_fwd: fwd, lanes_bwd: bwd, car_only, ring, surface }.laying();
        let points = crate::prof!("lr_ramp", if profile.eases_ramp_ends() { crate::roads::ease_ramp_ends(&points, fwd > 0, roads) } else { points });
        // Breaks at every waterline, so a bridge is exactly the span.
        let points = crate::prof!("lr_water", self.split_at_water(&points));
        // A height sample every so often, so a long straight way follows
        // the land instead of running dead straight between its ends. Only
        // ways that front nothing (highways, track): a street's vertices
        // decide where its parcels are cut.
        let points = if profile.sampled_heights() { crate::roads::sample_heights(&points, crate::roads::HEIGHT_SAMPLE) } else { points };
        if let Some(why) = crate::plan::line_fault(&points) {
            return Err(format!("a {what} was not laid: as built, {why}"));
        }
        // Levels follow the points wherever they moved or multiplied.
        let levels = if points == drawn { levels.to_vec() } else { crate::plan::carry_levels(drawn, levels, &points) };
        let (fwd, bwd) = match kind {
            RoadKind::Street if fwd == 0 && bwd == 0 => (1, 1),
            RoadKind::Street => (fwd, bwd),
            // [r41-rail] A railway's lanes are its tracks: one each way on a
            // double-track line, none on a single track.
            RoadKind::Rail if fwd > 0 && bwd > 0 => (1, 1),
            RoadKind::Path | RoadKind::Rail => (0, 0),
        };
        // [tools] Its ends as the network lays them (an end dropped on a
        // road takes that road's level: a raised road ramps down to it),
        // for its columns, before it is laid.
        let landed = crate::prof!("lr_as_built", key.map(|_| roads.as_built(&points, &levels, kind)));
        // [sc-street] A way of an older save keeps its old clearance.
        roads.laying_legacy = legacy.is_some_and(|l| l.before(way, super::RULES_FULL_HEADROOM));
        // [r25-roadfix] (A2) Each piece knows the way it was laid for.
        roads.laying_way = Some(way.0);
        // [r34-offroad] A gravel road's or dirt track's pieces are surfaced so.
        roads.laying_surface = surface;
        let pieces = crate::prof!("lr_add_polyline", roads.add_polyline_use(&points, &levels, fwd, bwd, kind, car_only));
        roads.laying_legacy = false;
        roads.laying_way = None;
        roads.laying_surface = crate::roads::WaySurface::Paved;
        let raised = match (key, landed) {
            (Some(k), Some((pts, lv))) => Some((k, pts, lv, profile.widths().deck)),
            _ => None,
        };
        Ok(LaidWay { way, points, levels, lanes_fwd: fwd, lanes_bwd: bwd, kind, car_only, pieces, raised })
    }

    /// [r30-roads] A road laid on its own into the city as it stands, as
    /// the build lays it (`lay_way`): what the hologram of the road being
    /// drawn and of a project's roads show. `id` is the plan's road it is
    /// (None: a new road, the newest). Cut by the rings as the plan cuts it
    /// (`layout_rings_levels`: a ring newer than the road takes the part
    /// inside it; a road newer than the ring is kept inside and out), an
    /// end on a ring it meets joins the ring there (at an arm's join within
    /// `RING_JOIN_MERGE`, where the rebuild puts both ends), then street
    /// ends a few metres off a junction join it.
    pub fn lay_preview(&self, id: Option<GestureId>, pts: &[Vec2], levels: &[f32], spec: WaySpec) -> LaidPreview {
        self.lay_preview_on(&self.roads, self.effective_plan(), id, pts, levels, spec)
    }

    /// `lay_preview` onto the network `base`, the rings' ages from `plan`.
    fn lay_preview_on(&self, base: &RoadNetwork, plan: &Plan, id: Option<GestureId>, pts: &[Vec2], levels: &[f32], spec: WaySpec) -> LaidPreview {
        let mut roads: RoadNetwork = crate::prof!("lp_clone", base.clone());
        let first_new = roads.nodes.len();
        let way = id.unwrap_or(GestureId(u64::MAX));
        let levels: Vec<f32> = (0..pts.len()).map(|i| levels.get(i).copied().unwrap_or(0.0)).collect();
        let mut stretches: Vec<(Vec<Vec2>, Vec<f32>)> = vec![(pts.to_vec(), levels.clone())];
        if spec.laying().ring_cuts() && !roads.rings.is_empty() && pts.len() >= 2 {
            let ages: Vec<(Ring, u64)> = plan.roundabouts().map(|(g, r)| (r, g.0)).collect();
            let rings: Vec<(Ring, u64)> = roads.rings.iter().map(|r| (*r, ages.iter().find(|(o, _)| o == r).map_or(0, |a| a.1))).collect();
            // [r30-roads] A road previewed is laid by today's rules: only
            // built roads keep the ring ends the old rule gave them
            // (`legacy_ways`, `mark_ways_laid_by`); a project's road is not
            // built yet, and a road of the city redrawn is laid by today's
            // (implementing forgets it, `project_check`).
            let layout = crate::roads::layout_rings_levels(&rings, &[(pts.to_vec(), Some(levels.clone()), way.0)]);
            stretches = layout.kept.into_iter().map(|(_, p)| {
                let l = if p == pts { levels.clone() } else { crate::plan::carry_levels(pts, &levels, &p) };
                (p, l)
            }).collect();
            for (p, _) in stretches.iter_mut() {
                let n = p.len();
                for i in [0, n - 1] {
                    // An end on a ring the road meets (judged on the whole
                    // road, as the layout judges it) joins it by the one
                    // ring-join rule.
                    if let Some(ring) = rings.iter().map(|r| r.0).find(|r| (p[i].distance(r.center) - r.radius).abs() < 1e-2) {
                        if crate::roads::ring_meets(&ring, pts, &levels) {
                            p[i] = roads.pin_ring_join(p[i], &ring, true, p[i]);
                        }
                    }
                }
            }
        }
        let mut ways = Vec::new();
        for (p, l) in stretches {
            if let Ok(w) = self.lay_way(&mut roads, way, &p, &l, spec.lanes_fwd, spec.lanes_bwd, spec.kind, spec.car_only, self.legacy_ways.as_ref()) {
                ways.push(w);
            }
        }
        // The city is welded already: only the nodes the road laid.
        if crate::prof!("lp_weld", roads.weld_close_street_nodes_from(first_new)) {
            roads.classify();
        }
        // Its own pieces only: a stretch it shares with a way already there
        // (track run along track to a switch) is that way's; a piece a weld
        // merged away is gone. [r30-roads] A piece split later (the way
        // crossing itself further on: a looped path) is its two halves:
        // the build has them (big82 road 292, blas62 roads 239 and 274 were
        // drawn 64-211 m shorter than built for this).
        for w in ways.iter_mut() {
            w.pieces = w.pieces.iter().flat_map(|&s| roads.live_pieces_of(s)).filter(|&s| roads.segment(s).way == Some(way.0)).collect();
        }
        // Its columns hold up its deck as built, as `lay_roads` has them.
        let deck = ways.iter().flat_map(|w| w.pieces.iter()).map(|&s| self.deck_half(roads.segment(s))).reduce(f32::max);
        for r in ways.iter_mut().filter_map(|w| w.raised.as_mut()) {
            r.3 = deck.unwrap_or(r.3);
        }
        LaidPreview { roads, ways, spans: Vec::new() }
    }

    /// [r30-roads] Road `id` of the master plan drawn again now: previewed
    /// (`lay_preview`) on the city laid without it, against the pieces the
    /// plan builds for it as its newest road (what implementing it would
    /// lay): how far each built piece's ends lie from the preview's pieces
    /// and back (metres, the worst), and both lengths. None when `id` is no
    /// road. The check behind "preview pieces == built pieces" (`lay_tests`,
    /// `examples/r30_rings_probe`). (A road older than others is laid
    /// before them, so its ends may land otherwise than one drawn now.)
    pub fn preview_vs_build(&self, id: GestureId) -> Option<PreviewCheck> {
        let g = self.master.gestures.get(&id).filter(|g| g.is_road())?;
        let Gesture::Road { lanes_fwd, lanes_bwd, kind, car_only, .. } = g else { return None };
        let mut without = self.master.clone();
        without.gestures.remove(&id);
        let (base, _) = self.lay_roads(&without);
        let newest = GestureId(u64::MAX);
        let mut with = without.clone();
        with.gestures.insert(newest, g.clone());
        let (built, _) = self.lay_roads(&with);
        let pv = self.lay_preview_on(&base, &with, None, &g.road_polyline(), &g.road_levels(), WaySpec::new(*kind, *lanes_fwd, *lanes_bwd, *car_only));
        let shown = pv.pieces();
        let made: Vec<(Vec2, Vec2)> = built.alive_segments().filter(|(_, s)| s.way == Some(newest.0)).map(|(sid, _)| built.segment_points(sid)).collect();
        let off = |p: Vec2, set: &[(Vec2, Vec2)]| set.iter().map(|&(a, b)| crate::geom::project_on_segment(p, a, b).1.distance(p)).fold(f32::INFINITY, f32::min);
        let worst = |from: &[(Vec2, Vec2)], to: &[(Vec2, Vec2)]| {
            from.iter().flat_map(|&(a, b)| [a, b, a.lerp(b, 0.5)]).map(|p| (off(p, to), p)).fold((0.0f32, Vec2::ZERO), |m, x| if x.0 > m.0 { x } else { m })
        };
        let len = |v: &[(Vec2, Vec2)]| v.iter().map(|(a, b)| a.distance(*b)).sum::<f32>();
        Some(PreviewCheck { built_off: worst(&made, &shown), shown_off: worst(&shown, &made), built_len: len(&made), shown_len: len(&shown) })
    }

    /// Lay the whole plan: the rings first (the arms snap onto them), then
    /// every road in the order it was drawn (`lay_way`), then street ends
    /// left a few metres off a junction join it.
    pub(in crate::world) fn lay_roads(&self, plan: &Plan) -> rebuild::LaidRoads {
        self.lay_roads_by(plan, self.legacy_ways.as_ref())
    }

    /// `lay_roads` with `legacy` for the city's `legacy_ways` (a plan about
    /// to be built, `works_of`).
    pub(super) fn lay_roads_by(&self, plan: &Plan, legacy: Option<&LaidBy>) -> rebuild::LaidRoads {
        crate::prof_scope!("lay_roads");
        let mut roads = RoadNetwork::default();
        let (built, rings) = crate::prof!("lr_built", Self::built_ways_by(plan, legacy));
        roads.rings = rings;
        let mut raised: Vec<(GestureId, (u64, Vec<Vec2>, Vec<f32>, f32))> = Vec::new();
        for (gid, drawn, levels, fwd, bwd, kind) in built {
            match self.lay_way(&mut roads, gid, &drawn, &levels, fwd, bwd, kind, plan.car_only(gid), legacy) {
                Ok(w) => raised.extend(w.raised.map(|r| (gid, r))),
                Err(why) => roads.faults.push(why),
            }
        }
        // [r4-flags-sim] Street ends left a few metres off a junction join it.
        if crate::prof!("lr_weld", roads.weld_close_street_nodes()) {
            roads.classify();
        }
        // The columns hold up each deck as built (`deck_half`).
        let decks = crate::world::pillars::way_decks(legacy, &roads);
        let raised = raised.into_iter().map(|(gid, (k, p, l, d))| (k, p, l, decks.get(&gid.0).copied().unwrap_or(d))).collect();
        (roads, raised)
    }
}
