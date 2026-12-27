//! The street mesh: [`generate_street`] and its passes (runs, nodes,
//! corners, mid-block crossings, signals).

use super::*;
use super::kit::KitColours;

/// Everything the passes of [`generate_street`] share, worked out once:
/// the runs and their height profiles, the junction corners, the tapers,
/// the curb cuts, each junction's mouths and each ramp's gore.
pub(super) struct StreetCtx<'a> {
    pub(super) inp: &'a StreetInput<'a>,
    pub(super) pal: &'a Palette,
    pub(super) roads: &'a RoadNetwork,
    pub(super) net: &'a LaneNetwork,
    /// Node heights (`StreetInput::heights`); empty on a flat city.
    pub(super) heights: &'a [f32],
    pub(super) asphalt_c: [f32; 4],
    pub(super) edge_c: [f32; 4],
    pub(super) centre_c: [f32; 4],
    pub(super) divider_c: [f32; 4],
    pub(super) kerb_c: [f32; 4],
    pub(super) kerb_cols: KerbColours,
    pub(super) runs: &'a [Run],
    /// Each run's height profile (none on a flat city), kept for the
    /// junction corners, which are set on the profiles of the two runs
    /// they join.
    pub(super) profiles: &'a [(Vec<Vec2>, Vec<f32>)],
    /// The profiles binned for lifting (`None` for a run on the datum).
    pub(super) lifts: Vec<Option<RunProfile<'a>>>,
    pub(super) corners: Corners,
    /// What the land value halfway along each run makes of its look.
    pub(super) worth: Vec<Worth>,
    /// The run arriving at each node on each segment.
    pub(super) arm_run: HashMap<(u32, u32), usize>,
    /// Where a road carries on with fewer or more lanes: (node, narrower
    /// run, taper path from the node, half widths at its two ends).
    pub(super) tapers: Vec<(NodeId, usize, Vec<Vec2>, f32, f32)>,
    pub(super) cuts: HashMap<u32, Vec<Cut>>,
    /// [rail-ends] Where trains cross the streets (`rail_path::trains_way`).
    trains: Vec<KeepClear>,
    /// Each junction's arms with their mouths (`junction::mouths`).
    pub(super) pad_mouths: HashMap<u32, Vec<Mouth>>,
    /// Each ramp's join with a highway: the ramp and where its own strips
    /// and markings begin.
    pub(super) gores: HashMap<u32, (SegmentId, f32)>,
    /// Plain joints: nodes where two runs of street meet end to end
    /// without carrying on as one (the lanes change, or a one-way street
    /// turns round), and the two run ends there (run, at its start).
    pub(super) joints: HashMap<u32, [(usize, bool); 2]>,
    /// [r23-roads] (GAP-6) Each approach's control by (node, segment),
    /// found once for the arm marks (not a scan of every approach per arm).
    pub(super) controls: HashMap<(u32, u32), nd_sim::traffic::Control>,
    /// [r25-walled] Each run's street-kit story (`kit::run_stories`); empty
    /// (no kits anywhere) when drawn without districts.
    pub(super) run_story: Vec<Option<nd_sim::stories::Story>>,
    /// [r25-walled] Each junction's kit story (`kit::node_stories`).
    pub(super) node_story: HashMap<u32, nd_sim::stories::Story>,
    /// [r33-play] Asked between runs and nodes by a drawing on another
    /// thread that may be called off (`generate_street_dressed_halting`).
    pub(super) halt: Option<&'a (dyn Fn() -> bool + Sync)>,
}

/// [r44-ground] What the land value along a street makes of its look, for its
/// drawing and its mark (`marks.rs`): the values move a hair with every car
/// that parks, and a street is drawn again only when something of this does.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Worth {
    /// Neglected: faded paint, potholes, cracked slabs, litter.
    pub(super) worn: bool,
    trees: bool,
    /// Wooden poles and wires.
    poles: bool,
    benches: bool,
    kiosks: bool,
    /// The sidewalks' grime, in steps too small to see.
    grime: u8,
}

impl Worth {
    const GRIME_STEPS: f32 = 32.0;

    pub(super) fn of(v: f32) -> Self {
        Self { worn: v < 0.35, trees: v > 0.42, poles: v < 0.4, benches: v > 0.35, kiosks: v < 0.55, grime: (crate::weathering::street_grime(v) * Self::GRIME_STEPS).round() as u8 }
    }

    fn grime(self) -> f32 {
        self.grime as f32 / Self::GRIME_STEPS
    }
}

impl<'a> StreetCtx<'a> {
    /// [r33-play] Whether the drawing was called off (the result is thrown away).
    pub(super) fn halted(&self) -> bool {
        self.halt.is_some_and(|h| h())
    }

    pub(super) fn new(inp: &'a StreetInput<'a>, runs: &'a [Run], profiles: &'a [(Vec<Vec2>, Vec<f32>)]) -> Self {
        let (pal, roads, net) = (inp.palette, inp.roads, inp.net);
        // Everything a street draws stands within its pavements and wires
        // (or a ramp's gore): well inside this reach.
        let lifts: Vec<Option<RunProfile>> = profiles
            .iter()
            .zip(runs)
            .map(|((p, z), run)| {
                z.iter().any(|h| *h != 0.0).then(|| {
                    let (lift, street) = (RunProfile::new(p, z, 40.0), roads.segment(run.first));
                    if street.is_street() { lift.with_bends(&run.points, street.half_width()) } else { lift }
                })
            })
            .collect();
        let corners = junction_corners(roads, net, runs);
        let worth = runs.iter().map(|r| Worth::of(inp.land_value.at(point_along(&r.points, path_length(&r.points) * 0.5).0))).collect();
        let arm_run = arm_runs(runs);
        let tapers: Vec<(NodeId, usize, Vec<Vec2>, f32, f32)> = (0..roads.nodes.len())
            .filter_map(|i| {
                let n = NodeId(i as u32);
                let alive: Vec<SegmentId> = roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_street()).collect();
                if alive.len() != 2 || roads.node(n).segments.iter().any(|&s| roads.segment(s).alive && !roads.segment(s).is_street()) {
                    return None;
                }
                lane_taper_at(roads, runs, n, &alive).map(|(ri, path, h0, h1)| (n, ri, path, h0, h1))
            })
            .collect();
        let cuts = crossing_cuts(roads, inp.midblock);
        let trains = (0..roads.nodes.len() as u32).flat_map(|i| trains_way(roads, NodeId(i))).collect();
        let pad_mouths: HashMap<u32, Vec<Mouth>> = (0..roads.nodes.len() as u32).filter(|&i| pad_node(roads, NodeId(i))).map(|i| (i, mouths(roads, net, NodeId(i)))).collect();
        let gores: HashMap<u32, (SegmentId, f32)> = (0..roads.nodes.len() as u32)
            .filter_map(|i| {
                let ramp = gore_ramp(roads, NodeId(i))?;
                let gl = gore_lines(roads, NodeId(i), ramp)?;
                Some((i, (ramp, if gl.clear.is_finite() { gl.clear } else { gl.parted })))
            })
            .collect();
        let mut joints: HashMap<u32, [(usize, bool); 2]> = HashMap::new();
        for i in 0..roads.nodes.len() as u32 {
            let n = NodeId(i);
            if pad_mouths.contains_key(&i) || gores.contains_key(&i) || tapers.iter().any(|t| t.0 == n) {
                continue;
            }
            let alive: Vec<SegmentId> = roads.node(n).segments.iter().copied().filter(|&s| roads.segment(s).alive).collect();
            if alive.len() != 2 || alive.iter().any(|&s| !roads.segment(s).is_street() || roads.segment(s).ring) {
                continue;
            }
            let ends: Vec<(usize, bool)> = alive.iter().filter_map(|&s| arm_run.get(&(i, s.0)).map(|&ri| (ri, runs[ri].start_node == n && runs[ri].end_segs[0] == Some(s)))).collect();
            if ends.len() == 2 && ends[0].0 != ends[1].0 {
                joints.insert(i, [ends[0], ends[1]]);
            }
        }
        let (paving_c, kerb_c) = (rgba(pal.paving), rgba(pal.curb));
        Self {
            inp,
            pal,
            roads,
            net,
            heights: inp.heights,
            asphalt_c: rgba(pal.asphalt),
            edge_c: rgba(pal.lane_marker),
            centre_c: rgba(pal.centre_line),
            divider_c: rgba(pal.lane_divider),
            kerb_c,
            kerb_cols: KerbColours { kerb: kerb_c, paving: paving_c, tactile: rgba(pal.tactile), grime: 0.0 },
            runs,
            profiles,
            lifts,
            corners,
            worth,
            arm_run,
            tapers,
            cuts,
            trains,
            pad_mouths,
            gores,
            joints,
            controls: net.approaches.iter().map(|a| ((a.node.0, a.segment.0), a.control)).collect(),
            run_story: Vec::new(),
            node_story: HashMap::new(),
            halt: None,
        }
    }

    /// [r25-walled] The street kit run `ri` is drawn with (`None`: plain).
    pub(super) fn kit(&self, ri: usize) -> Option<&'static super::kit::StreetKit> {
        self.run_story.get(ri).copied().flatten().and_then(super::kit::kit_for)
    }

    /// [r25-walled] The street kit of junction `n` (`None`: plain).
    pub(super) fn node_kit(&self, n: u32) -> Option<&'static super::kit::StreetKit> {
        self.node_story.get(&n).copied().and_then(super::kit::kit_for)
    }

    /// Is junction `n` drawn worn (a cheap one, or in a worn kit)?
    pub(super) fn node_worn(&self, n: u32) -> bool {
        Worth::of(self.inp.land_value.at(self.roads.node(NodeId(n)).pos)).worn || self.node_kit(n).is_some_and(|k| k.worn)
    }

    /// [r25-walled] Run `ri`'s asphalt (its kit's tint).
    pub(super) fn asphalt_run(&self, ri: usize) -> [f32; 4] {
        self.kit(ri).map_or(self.asphalt_c, |k| k.asphalt_c(self.pal))
    }

    /// [r25-walled] Junction `n`'s asphalt.
    /// [r34-offroad] Where only gravel roads or dirt tracks meet, theirs.
    pub(super) fn asphalt_node(&self, n: u32) -> [f32; 4] {
        let node = NodeId(n);
        let mut arms = self.roads.node(node).segments.iter().map(|&s| self.roads.segment(s)).filter(|s| s.alive && s.is_street()).peekable();
        if arms.peek().is_some() && arms.clone().all(|s| s.is_track()) {
            let sf = arms.next().map_or(nd_sim::roads::WaySurface::Gravel, |s| s.surface);
            return crate::color::rgba(super::track_colours(self.pal, sf).0);
        }
        self.node_kit(n).map_or(self.asphalt_c, |k| k.asphalt_c(self.pal))
    }

    /// [r25-walled] Kerb and paving colours under a kit.
    pub(super) fn kerb_cols_kit(&self, kit: Option<&super::kit::StreetKit>) -> KerbColours {
        match kit {
            None => self.kerb_cols,
            Some(k) => KerbColours { kerb: k.kerb_c(self.pal), paving: k.paving_c(self.pal), grime: self.kerb_cols.grime.max(k.grime), ..self.kerb_cols },
        }
    }

    /// #9 (vi) At a plain joint where run `ri` ends (at its start or
    /// not) and the road bends, the line through the node its carriageway
    /// is cut along: the bisector of the bend, which the other run's
    /// carriageway is cut along too, so the two meet edge to edge instead
    /// of both running on to the node with square ends and overlapping
    /// in the same plane on the inside of the bend. `None` on a straight
    /// joint (square ends already meet) or a hairpin.
    pub(super) fn joint_cut(&self, ri: usize, start: bool) -> Option<(Vec2, Vec2)> {
        let run = &self.runs[ri];
        let node = if start { run.start_node } else { run.end_node };
        let ends = self.joints.get(&node.0)?;
        let &(oi, ostart) = ends.iter().find(|e| **e != (ri, start))?;
        let other = &self.runs[oi];
        let (n, k) = (run.points.len(), other.points.len());
        if n < 2 || k < 2 {
            return None;
        }
        let here = self.roads.node(node).pos;
        let mine = if start { run.points[1] } else { run.points[n - 2] };
        let away = if ostart { other.points[1] } else { other.points[k - 2] };
        let (din, dout) = ((here - mine).normalize_or_zero(), (away - here).normalize_or_zero());
        let bend = din.dot(dout);
        if !(bend < 0.9999 && bend > 0.5) {
            return None;
        }
        let w = (din.perp() + dout.perp()).normalize_or_zero();
        (w != Vec2::ZERO).then_some((here, w))
    }

    /// [r46-tables] At a joint where the road turns too sharply for that, the line
    /// painted along run `ri`'s inner edge ends where it meets the other run's: the
    /// side it is on, and how far back from the node. (Both went on to the node,
    /// across each other's lanes.)
    fn inner_line_end(&self, ri: usize, start: bool) -> Option<(f32, f32)> {
        let run = &self.runs[ri];
        let node = if start { run.start_node } else { run.end_node };
        let &(oi, ostart) = self.joints.get(&node.0)?.iter().find(|e| **e != (ri, start))?;
        let away = |r: usize, start: bool| match &self.runs[r].points[..] {
            [a, b, ..] if start => Some((*b - *a).normalize_or_zero()),
            [.., a, b] if !start => Some((*a - *b).normalize_or_zero()),
            _ => None,
        };
        let (u, v) = (away(ri, start)?, away(oi, ostart)?);
        let (cos, sin) = (u.dot(v), u.perp_dot(v).abs());
        if cos < -0.5 || sin < 0.05 {
            return None;
        }
        let line = |r: usize| self.roads.segment(self.runs[r].first).half_width() - SHOULDER * 0.5;
        let along = if start { u } else { -u };
        Some((v.dot(along.perp()).signum(), ((line(oi) + line(ri) * cos) / sin).max(0.0)))
    }

    /// The line run `ri` is drawn along: its profile's points, and a
    /// roundabout's ring around its circle. A long street's inner height
    /// samples become vertices of its carriageway, curbs and sidewalks: drawn
    /// through its nodes alone, a street over a rise ran straight from end to
    /// end under the profile the ground and the cars follow, and the built
    /// ground covered its asphalt. And a ring drawn through its nodes alone
    /// was a polygon, its outer sidewalk a run of straight facets and its
    /// inner edge cutting into the island: it has a vertex every 3 m or so.
    pub(super) fn path(&self, ri: usize) -> Vec<Vec2> {
        let nodes = &self.runs[ri].points;
        let points = if self.heights.is_empty() { nodes } else { &self.profiles[ri].0 };
        let Some(ring) = self.ring(ri) else { return points.clone() };
        // [r45-pads] A sample between two of the ring's nodes lies on the chord
        // between them, inside the circle by 40 cm and more: the ring swerved in
        // at each, and beside a junction its asphalt began askew to the pad, a
        // wedge of bare ground 5 m long between the two.
        let round = |p: &Vec2| if nodes.contains(p) { *p } else { ring.center + (*p - ring.center).normalize_or_zero() * ring.radius };
        arc_points(&points.iter().map(round).collect::<Vec<_>>(), ring.center, ring.radius)
    }

    /// The roundabout run `ri` is the ring of.
    fn ring(&self, ri: usize) -> Option<&nd_sim::roads::Ring> {
        let first = self.runs[ri].first;
        self.roads.segment(first).ring.then(|| self.roads.ring_of_segment(first).and_then(|k| self.roads.rings.get(k))).flatten()
    }

    /// A roundabout's ring has a curb and sidewalk around its outside only,
    /// which the arms' corners run into; its inner edge is the mountable
    /// apron. The side of run `ri` (drawn along `pts`) that faces out.
    pub(super) fn ring_out(&self, ri: usize, pts: &[Vec2], hw: f32) -> Option<f32> {
        self.ring(ri).map(|ring| {
            let (mid, d) = point_along(pts, path_length(pts) * 0.5);
            if (mid + Vec2::new(-d.y, d.x) * hw).distance(ring.center) > ring.radius { 1.0f32 } else { -1.0 }
        })
    }

    pub(super) fn node_r(&self, n: NodeId) -> f32 {
        self.net.node_radius.get(n.0 as usize).copied().unwrap_or(4.0)
    }

    pub(super) fn node_z(&self, n: NodeId) -> f32 {
        self.heights.get(n.0 as usize).copied().unwrap_or(0.0)
    }

    /// The height of run `ri` beside `p` (0 on the datum).
    pub(super) fn run_z(&self, ri: usize, p: Vec2) -> f32 {
        self.lifts.get(ri).and_then(|l| l.as_ref()).map_or(0.0, |l| l.height(p))
    }

    /// Is run `ri` set on heights that change along it? (Not a tunnel: its
    /// bore has mitered corners alone, `bore_shell`, and its road with it.)
    pub(super) fn climbs(&self, ri: usize) -> bool {
        !self.roads.segment(self.runs[ri].first).tunnel && self.lifts.get(ri).and_then(|l| l.as_ref()).is_some_and(|l| l.climbs())
    }

    /// The curb line `offset` beside run `ri`'s points `pts`, with the points
    /// it needs to take the run's heights around a bend (`offset_bends`), and at
    /// each the way out from it: its sidewalk's lines are lines beside the run
    /// too. [r45-raised] Laid beside the curb line, whose pieces around a sharp
    /// bend point elsewhere, they had their corners up to 15 cm off the middle
    /// of a hairpin, at the height of one leg and not midway (`Nearest`).
    /// [r46-tables] The far edge counts, not what is beside the curb: on the
    /// inside of a bend the two turn at places of their own (`offset_line`).
    pub(super) fn curb(&self, ri: usize, pts: &[Vec2], offset: f32) -> [Vec<Vec2>; 2] {
        // [r45-crew] (Along a circle square to that, so two pieces of it meet
        // without a gap.)
        if let (Some(ring), Some(out)) = (self.ring(ri), self.ring_out(ri, pts, offset.abs())) {
            let ways: Vec<Vec2> = pts.iter().map(|p| (*p - ring.center).normalize_or_zero() * out * offset.signum()).collect();
            return [pts.iter().zip(&ways).map(|(p, n)| *p + *n * offset.abs()).collect(), ways];
        }
        let line = |o: f32| if self.climbs(ri) { offset_bends(pts, o, offset) } else { offset_line(pts, o) };
        let face = line(offset);
        let out = line(offset + SIDEWALK.copysign(offset)).into_iter().zip(&face).map(|(q, p)| (q - *p) / SIDEWALK).collect();
        [face, out]
    }

    /// The height at `p` between two arms (runs) of junction `node`: the
    /// node's and the arms' rises beside `p`, the greater of two that climb,
    /// the deeper of two that fall, and both together where one climbs and
    /// the other falls. So a road running straight on, or past a level side
    /// street, keeps its own slope. [r44-bends] The two rises were always
    /// added up, which counts the same climb twice in a corner: between two
    /// streets climbing (or falling) from a junction side by side its asphalt
    /// stood a meter and more over (or sank under) both of them.
    pub(super) fn between_arms(&self, node: NodeId, arms: [usize; 2], p: Vec2) -> f32 {
        let z0 = self.node_z(node);
        let [a, b] = arms.map(|ri| self.run_z(ri, p) - z0);
        z0 + a.max(b).max(0.0) + a.min(b).min(0.0)
    }

    /// The heights of junction `node`'s `corner`, by place: between its two
    /// arms (`between_arms`), and bent onto each arm toward its end of the
    /// curb, so the corner meets both arms' own curbs and sidewalks without a
    /// step.
    pub(super) fn corner_z<'c>(&'c self, node: NodeId, corner: &'c Corner) -> impl Fn(Vec2) -> f32 + use<'a, 'c> {
        let arms = corner.arms.map(|a| a.0);
        // How far the height between the arms is off each at that arm's end.
        let off = [(0, corner.kerb.first()), (1, corner.kerb.last())].map(|(k, end)| end.map_or(0.0, |&p| self.between_arms(node, arms, p) - self.run_z(arms[k], p)));
        move |p| {
            // Bent over each half of the curb only.
            let v = corner.around(p);
            let (wa, wb) = (1.0 - nd_sim::geom::smoothstep(0.0, 0.5, v), nd_sim::geom::smoothstep(0.5, 1.0, v));
            self.between_arms(node, arms, p) - wa * off[0] - wb * off[1]
        }
    }

    /// Where the crosswalks over the arms of `corner` cut its curb.
    pub(super) fn corner_cuts(&self, corner: &Corner) -> Vec<Cut> {
        corner.arms.iter().flat_map(|a| self.cuts.get(&a.2 .0).into_iter().flatten().copied()).collect()
    }

    /// Whether `p` lies on some carriageway at height `z`.
    pub(super) fn on_carriageway(&self, p: Vec2, z: f32) -> bool {
        junction::on_carriageway(self.roads, self.heights, self.inp.inner, p, z, 0.05)
    }

    /// [fix/buildings-ui] Whether a prop `height` tall and `reach` wide at
    /// `p` on run `ri` would stand under (and poke through) another way's
    /// deck.
    pub(super) fn under_deck(&self, ri: usize, p: Vec2, reach: f32, height: f32) -> bool {
        junction::under_deck(self.roads, self.heights, self.inp.inner, p, self.run_z(ri, p), reach, height)
    }

    /// (carriageway, markings) set-back of a run's end at `node` on `seg`:
    /// a junction's mouth and stop line, or where a ramp is clear of the
    /// highway it joins.
    pub(super) fn end_trim(&self, node: NodeId, seg: Option<SegmentId>) -> (f32, f32) {
        let Some(seg) = seg else { return (0.0, 0.0) };
        if let Some(m) = self.pad_mouths.get(&node.0).and_then(|v| v.iter().find(|m| m.seg == seg)) {
            return (m.at, m.marks);
        }
        match self.gores.get(&node.0) {
            Some(&(ramp, d)) if ramp == seg => (d, d),
            _ => (0.0, 0.0),
        }
    }

    /// [sweep-visual] The other arms of a pad junction or ([r45-crew]) of a
    /// highway's fork, as polylines with their half widths (only those that front
    /// nothing, a ramp or a highway, with `ramps_only`). A fork has no pad, and the
    /// sidewalk of an ordinary street that leaves a highway there lay straight
    /// across the highway's lanes.
    pub(super) fn others_at(&self, node: NodeId, seg: Option<SegmentId>, ramps_only: bool) -> Vec<(Vec<Vec2>, f32)> {
        let arms: Vec<SegmentId> = match self.pad_mouths.get(&node.0) {
            Some(list) => list.iter().map(|m| m.seg).collect(),
            None if junction::gore_ramp(self.roads, node).is_some() => self.roads.streets_at(node).collect(),
            None => return Vec::new(),
        };
        junction::arms_beside(self.roads, self.runs, &self.arm_run, node, &arms, seg, ramps_only)
    }

    /// A street that just ends (no other street or track at its end): kerbed
    /// round its end, no pad. [r45-crew] Footpaths may go on from there, but not
    /// off a raised street's end: beside them its asphalt broke off with no curb,
    /// and its sidewalks ended 5 m before it, though people walk around the end.
    pub(super) fn dead_end(&self, n: NodeId) -> bool {
        let alive = || self.roads.node(n).segments.iter().copied().filter(|&s| self.roads.segment(s).alive);
        let path = |s: SegmentId| self.roads.segment(s).kind == RoadKind::Path;
        self.roads.street_degree(n) == 1 && alive().filter(|&s| !path(s)).count() == 1 && (alive().count() == 1 || !alive().any(|s| super::deck::raised(self.roads, s)))
    }

    /// Set the run drawn last on its profile once it is complete.
    pub(super) fn finish_run(&self, g: &mut Geometry, drawn: &mut Option<(Vec<usize>, usize)>) {
        if let Some((from, ri)) = drawn.take() {
            if let Some(Some(profile)) = self.lifts.get(ri) {
                lift_since(g, &from, |p| profile.height(p));
            }
        }
    }
}

/// Move what was drawn since `marks` (surface, vertex and index counts)
/// onto each surface's weathered variant.
pub(super) fn weather_tail(g: &mut Geometry, marks: Vec<(Surface, usize, usize)>) {
    for (s, v, i) in marks {
        if let Some(w) = s.worn() {
            let tail = g.part(s).take_from(v, i);
            g.part(w).append(&tail);
        }
    }
}

/// Where each surface's mesh stands now, for [`weather_tail`].
pub(super) fn worn_marks(g: &Geometry) -> Vec<(Surface, usize, usize)> {
    [Asphalt, Paving, Concrete].iter().map(|s| (*s, g.get(*s).positions.len(), g.get(*s).indices.len())).collect()
}

/// Draw with `draw`, then raise what it drew by `z`.
pub(super) fn at_height(g: &mut Geometry, z: f32, draw: impl FnOnce(&mut Geometry)) {
    let from = marks(g);
    draw(g);
    if z != 0.0 {
        lift_since(g, &from, |_| z);
    }
}

/// A zebra across a carriageway of half width `hw`: stripes from `c0` to
/// `c1` (along the road), a metre apart across it along `right`, but for
/// those `skip` turns down (by their offset across).
#[allow(clippy::too_many_arguments)]
pub(super) fn zebra(g: &mut Geometry, pal: &Palette, c0: Vec2, c1: Vec2, right: Vec2, hw: f32, skip: impl Fn(f32) -> bool) {
    let mut s = -hw + SHOULDER + 0.4;
    while s < hw - SHOULDER - 0.2 {
        if !skip(s) {
            g.part(Paint).ground_strip(&[c0 + right * s, c1 + right * s], 0.5, MARK_Y + 0.002, rgba(mul(pal.lane_marker, 0.9)));
        }
        s += 1.0;
    }
}

pub fn generate_street(inp: &StreetInput) -> Geometry {
    generate_street_dressed(inp, None).0
}

/// [r45-raised] What the raised streets among them stand on, alone.
pub fn street_decks(inp: &StreetInput) -> Geometry {
    street_cells(inp, None, f32::INFINITY, false, None, &|| false, |c| c.decks).and_then(|mut cells| cells.pop()?.done).unwrap_or_default()
}

/// [r25-walled] [`generate_street`] with the district stories' street kits
/// (`kit.rs`): streets in a district whose story has a kit are drawn in it,
/// and what the kits add beside the street mesh (wires, clutter, puddles,
/// lamp tones) comes back as the [`super::kit::StreetDressing`]. Without
/// districts, or with no kit story on the map, the street is exactly
/// [`generate_street`]'s.
pub fn generate_street_dressed(inp: &StreetInput, districts: Option<&nd_sim::districts::Districts>) -> (Geometry, super::kit::StreetDressing) {
    generate_street_dressed_halting(inp, districts, &|| false).expect("never halted")
}

/// [r33-play] [`generate_street_dressed`] for a drawing on another thread:
/// `halt` is asked between the passes and every few runs and nodes, and
/// None comes back as soon as it says stop (a player's edit waiting for the
/// world the drawing reads). Not halted, the same geometry.
pub fn generate_street_dressed_halting(inp: &StreetInput, districts: Option<&nd_sim::districts::Districts>, halt: &(dyn Fn() -> bool + Sync)) -> Option<(Geometry, super::kit::StreetDressing)> {
    let all = street_cells(inp, districts, f32::INFINITY, false, None, halt, |c| c)?.pop();
    Some(all.and_then(|c| c.done).map_or_else(Default::default, |c| (c.geo, c.dress)))
}

/// [r44-ground] The streets of one square of the map: every run, junction,
/// crossing and post whose middle lies in it, whole.
pub struct StreetCell {
    /// Which square: its corner over its side.
    pub key: (i32, i32),
    pub geo: Geometry,
    /// [r45-raised] What the raised ones among them stand on.
    pub decks: Geometry,
    pub dress: super::kit::StreetDressing,
}

/// Whether the square at a corner with that mark is drawn already.
pub type Known<'a> = &'a (dyn Fn((i32, i32), CellMark) -> bool + Sync);

/// A square of [`street_cells`]: what `done` made of it (None: `known`) and
/// the mark it has (empty when nothing was asked).
pub struct CellDone<R> {
    pub key: (i32, i32),
    pub mark: CellMark,
    pub done: Option<R>,
}

/// [r44-ground] The streets in squares `side` meters wide, drawn on several
/// threads, each handed to `done` on the thread that drew it. An edit leaves
/// the squares it does not touch as they were, to the bit: the renderer keeps
/// those on the graphics card. A square whose mark is `known` is not drawn.
/// Together the squares hold what one drawing of all the streets does. None:
/// `halt`ed. `live`: their trees as instances ([`Geometry::live_trees`]).
pub fn street_cells<R: Send>(inp: &StreetInput, districts: Option<&nd_sim::districts::Districts>, side: f32, live: bool, known: Option<Known>, halt: &(dyn Fn() -> bool + Sync), done: impl Fn(StreetCell) -> R + Sync) -> Option<Vec<CellDone<R>>> {
    if halt() {
        return None;
    }
    let runs = build_runs(inp.roads);
    let node_z = |n: NodeId| inp.heights.get(n.0 as usize).copied().unwrap_or(0.0);
    let profiles: Vec<(Vec<Vec2>, Vec<f32>)> = if inp.heights.is_empty() { Vec::new() } else { crate::par::par_map(&runs, 256, |r| run_profile(inp.roads, r, &node_z, inp.inner)) };
    let mut cx = StreetCtx::new(inp, &runs, &profiles);
    cx.halt = Some(halt);
    if halt() {
        return None;
    }
    if let Some(d) = districts.filter(|d| d.all().any(|x| x.story.is_some_and(|s| super::kit::kit_for(s).is_some()))) {
        cx.run_story = super::kit::run_stories(inp.roads, &runs, d);
        cx.node_story = super::kit::node_stories(inp.roads, &cx.arm_run, &cx.run_story);
        for (ri, k) in cx.run_story.iter().enumerate() {
            if k.is_some_and(|s| super::kit::kit_for(s).is_some_and(|k| k.worn)) {
                cx.worth[ri].worn = true;
            }
        }
    }
    let mut items: Vec<((i32, i32), CellItems)> = CellItems::of(&cx, side).into_iter().collect();
    // The longest first, so no thread is left alone with one at the end (a
    // street kit's streets take several times as long).
    let long = |it: &CellItems| it.runs.iter().map(|&r| path_length(&runs[r].points) * if cx.run_story.get(r).copied().flatten().is_some_and(|s| super::kit::kit_for(s).is_some()) { 5.0 } else { 1.0 }).sum::<f32>();
    items.sort_by_cached_key(|(_, it)| std::cmp::Reverse(long(it) as u32));
    let cx = &cx;
    let marks = known.map(|_| super::marks::Marks::new(cx));
    let cells = crate::par::par_map(&items, 2, |(key, it)| {
        let mark = marks.as_ref().map(|m| m.cell(cx, it)).unwrap_or_default();
        if known.is_some_and(|k| k(*key, mark)) {
            return Some(CellDone { key: *key, mark, done: None });
        }
        let mut c = StreetCell { key: *key, geo: Geometry::with_live_trees(live), decks: Geometry::default(), dress: Default::default() };
        draw_runs(cx, &it.runs, &mut c.geo, &mut c.dress);
        // [r23-roads] (GAP-6) The last: stop and give-way signs and markings.
        let passes: [fn(&StreetCtx, &CellItems, &mut Geometry); 7] = [draw_roundabout_aprons, draw_nodes, draw_corners, draw_midblock, draw_ped_signals, draw_signals, super::road_signs::draw_priority_signs];
        for pass in passes {
            if cx.halted() {
                return None;
            }
            pass(cx, it, &mut c.geo);
        }
        super::deck::draw_decks(cx, it, &mut c.decks);
        (!cx.halted()).then(|| CellDone { key: *key, mark, done: Some(done(c)) })
    });
    cells.into_iter().collect()
}

/// [r44-ground] What is drawn in one square of the map ([`street_cells`]), by
/// where its middle lies: runs, roundabouts, nodes, corners' nodes and
/// mid-block crossings by index, posts and signs as worked out for all.
#[derive(Default)]
pub(super) struct CellItems {
    pub(super) runs: Vec<usize>,
    pub(super) rings: Vec<usize>,
    pub(super) nodes: Vec<u32>,
    pub(super) corners: Vec<u32>,
    pub(super) midblock: Vec<usize>,
    pub(super) peds: Vec<PedSignalPost>,
    pub(super) signals: Vec<super::signals::SignalGroup>,
    pub(super) signs: Vec<super::road_signs::PrioritySign>,
}

impl CellItems {
    fn of(cx: &StreetCtx, side: f32) -> BTreeMap<(i32, i32), CellItems> {
        let (roads, net) = (cx.roads, cx.net);
        let mut out: BTreeMap<(i32, i32), CellItems> = BTreeMap::new();
        let square = |p: Vec2| ((p.x / side).floor() as i32, (p.y / side).floor() as i32);
        for (i, run) in cx.runs.iter().enumerate() {
            out.entry(square(point_along(&run.points, path_length(&run.points) * 0.5).0)).or_default().runs.push(i);
        }
        for (i, ring) in roads.rings.iter().enumerate() {
            out.entry(square(ring.center)).or_default().rings.push(i);
        }
        for (i, node) in roads.nodes.iter().enumerate().filter(|(_, n)| !n.segments.is_empty()) {
            out.entry(square(node.pos)).or_default().nodes.push(i as u32);
        }
        for &n in cx.corners.by_node.keys() {
            out.entry(square(roads.node(NodeId(n)).pos)).or_default().corners.push(n);
        }
        for (i, &(sid, t)) in cx.inp.midblock.iter().enumerate() {
            let (a, b) = roads.segment_points(sid);
            out.entry(square(a.lerp(b, t))).or_default().midblock.push(i);
        }
        for post in ped_signal_posts_at(roads, net, &cx.corners) {
            out.entry(square(post.pole)).or_default().peds.push(post);
        }
        for post in signal_groups(roads, net, &cx.corners) {
            out.entry(square(post.pole)).or_default().signals.push(post);
        }
        for s in super::road_signs::priority_signs_at(roads, net, &cx.corners) {
            out.entry(square(s.pole)).or_default().signs.push(s);
        }
        out
    }
}

/// Every run: carriageway, markings, kerbs, pavements and furniture, each
/// set on its profile and (on a cheap street) moved onto the worn surfaces
/// once drawn.
pub(super) fn draw_runs(cx: &StreetCtx, runs: &[usize], g: &mut Geometry, dress: &mut super::kit::StreetDressing) {
    // Where a neglected run started in each weathered surface's mesh: its
    // carriageway, kerbs and slabs move onto the worn materials once drawn.
    let mut worn_from: Option<Vec<(Surface, usize, usize)>> = None;
    // The run drawn last and where its drawing began, to set it on its
    // profile once it is complete (runs end at several returns).
    let mut drawn: Option<(Vec<usize>, usize)> = None;
    for (k, &ri) in runs.iter().enumerate() {
        // [r33-play] Called off: stop (the caller throws the result away).
        if k % 32 == 31 && cx.halted() {
            return;
        }
        cx.finish_run(g, &mut drawn);
        if let Some(marks) = worn_from.take() {
            weather_tail(g, marks);
        }
        draw_run(cx, g, dress, ri, &mut drawn, &mut worn_from);
    }
    cx.finish_run(g, &mut drawn);
    if let Some(marks) = worn_from.take() {
        weather_tail(g, marks);
    }
}

pub(super) fn draw_run(cx: &StreetCtx, g: &mut Geometry, dress: &mut super::kit::StreetDressing, ri: usize, drawn: &mut Option<(Vec<usize>, usize)>, worn_from: &mut Option<Vec<(Surface, usize, usize)>>) {
    let (pal, roads, run) = (cx.pal, cx.roads, &cx.runs[ri]);
    if !cx.heights.is_empty() {
        *drawn = Some((marks(g), ri));
    }
    let seg = roads.segment(run.first);
    if !cx.inp.layer.keeps(seg.tunnel) {
        return;
    }
    let hw = seg.half_width();
    let mut rng = rng_for(cx.inp.seed ^ (run.first.0 as u64 * 7919), 3);
    let pts = &cx.path(ri);
    if path_length(pts) < 0.5 {
        return;
    }
    if run.kind == RoadKind::Path {
        // [r1-roads] (K14) A ramp a footbridge took over ends at its top.
        let mut pts = pts.clone();
        for &(r, n) in cx.inp.joined_ramps {
            let at_r = roads.node(r).pos;
            let Some(k) = (0..pts.len()).min_by(|&a, &b| pts[a].distance(at_r).total_cmp(&pts[b].distance(at_r))).filter(|&k| pts[k].distance(at_r) < 1.0) else { continue };
            if run.end_node == n && k > 0 {
                pts.truncate(k + 1);
            } else if run.start_node == n && k + 1 < pts.len() {
                pts.drain(..k);
            }
        }
        if path_length(&pts) >= 0.5 {
            // How high the streets at one of its ends lie by `p`.
            let street = |n: NodeId, p: Vec2| {
                let by = roads.streets_at(n).map(|s| {
                    let (a, b) = roads.segment_points(s);
                    let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                    (q.distance(p), nd_sim::landscape::way_height(roads, cx.heights, cx.inp.inner, s, t))
                });
                by.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |x| x.1)
            };
            footpath(g, pal, roads, run, &pts, &mut rng, cx.lifts.get(ri).and_then(Option::as_ref), street);
        }
        return;
    }
    if run.kind == RoadKind::Rail {
        railway(g, pal, roads, run, pts);
        return;
    }
    // [r34-offroad] A gravel road or dirt track: no kerbs, paint or lamps.
    if seg.is_track() {
        let (c0, _) = cx.end_trim(run.start_node, run.end_segs[0]);
        let (c1, _) = cx.end_trim(run.end_node, run.end_segs[1]);
        let cut = if c0 == 0.0 && c1 == 0.0 { pts.clone() } else { trim(pts, c0, c1) };
        if cut.len() >= 2 {
            track_run(g, pal, &cut, hw, run.lanes_fwd + run.lanes_bwd, seg.surface, &mut rng);
        }
        return;
    }
    // Cheap streets are neglected: faded markings, potholes, cracked
    // slabs and litter. The land value in the middle of the run decides.
    let grit = cx.worth[ri].worn;
    if grit {
        *worn_from = Some(worn_marks(g));
    }
    let ring_out = cx.ring_out(ri, pts, hw);
    draw_carriageway(cx, g, ri, run, pts, hw, grit, ring_out);

    // Kerbs and pavements stop short of the junction pads, each side as
    // far back as the rounded corner it runs into needs
    // (`junction_corners`); street furniture keeps to this stretch.
    let t0 = cx.node_r(run.start_node) + 0.6;
    let t1 = cx.node_r(run.end_node) + 0.6;
    let walk = trim(pts, t0, t1);
    // Highways and ramps have hard shoulders, not pavements: a low
    // barrier at the edge and lamps, nothing else beside them.
    let motorway = seg.is_motorway() || (seg.ring && ring_out.is_none());
    if walk.len() < 2 && (motorway || seg.tunnel) {
        return;
    }
    if motorway {
        draw_hard_shoulders(cx, g, ri, run, pts, &walk, hw);
        return;
    }
    if seg.tunnel {
        // The bore: like a ramp, a way for traffic only (nobody walks
        // or parks in it), so no pavements: a low safety kerb at the
        // shoulder, then the tube (`bore_shell`) with its lamp lines and
        // no street furniture. `nd_procgen::terrain` sizes the portal
        // arch to the tube's walls (`TUNNEL_WALL`).
        for side in [-1.0f32, 1.0] {
            g.part(Concrete).path_box(&walk, side * (hw + 0.2), 0.4, 0.0, 0.35, cx.kerb_c);
        }
        bore_shell(g, &walk, hw, rgba(mul(pal.concrete(0), 0.75)), rgba(mul(pal.concrete(0), 0.5)), rgba(mul(pal.street_lamp, 0.9)));
        return;
    }
    let kerb_ends = draw_kerbs(cx, g, ri, run, pts, hw, (t0, t1));
    if ring_out.is_none() {
        for (start, node) in [(true, run.start_node), (false, run.end_node)] {
            if cx.dead_end(node) {
                let (p, d) = if start { let (p, d) = point_along(pts, 0.0); (p, -d) } else { point_along(pts, path_length(pts)) };
                cul_de_sac(g, p, d, hw, &cx.kerb_cols);
            }
        }
    }
    // (A block too short for furniture has its curbs all the same.)
    if walk.len() < 2 {
        return;
    }
    if let Some(side) = ring_out {
        // Round the ring: lamps on the outer pavement, nothing else.
        let walk_line = Polyline::new(&walk);
        let len = path_length(&walk);
        let mut s = 6.0;
        while s < len - 4.0 {
            let (p, d) = walk_line.at(s);
            let q = p + Vec2::new(-d.y, d.x) * side * (hw + 0.95);
            if !cx.on_carriageway(q, cx.run_z(ri, q)) && !cx.under_deck(ri, q, 0.8, 11.0) {
                lamp_post_world(g, q, STREET_LAMP_H, pal.street_lamp);
            }
            s += 28.0;
        }
        return;
    }
    draw_furniture(cx, g, dress, ri, run, pts, &walk, hw, (t0, t1), kerb_ends, &mut rng);
    if grit {
        street_grit(g, pal, &walk, hw, path_length(&walk), &mut rng);
    }
}

/// A run's carriageway, cut back at each end to the junction's mouth (or a
/// ramp's gore), with its edge lines, lane lines, centre line and, on a
/// one-way road, travel arrows.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_carriageway(cx: &StreetCtx, g: &mut Geometry, ri: usize, run: &Run, pts: &Vec<Vec2>, hw: f32, grit: bool, ring_out: Option<f32>) {
    let total = run.lanes_fwd as f32 + run.lanes_bwd as f32;
    // [r25-walled] A kit's paint: faded in the Walled Quarter.
    let paint_k = cx.kit(ri).map_or(1.0, |k| k.markings);
    let fade = |c: [f32; 4]| if grit { [c[0] * 0.5 * paint_k, c[1] * 0.5 * paint_k, c[2] * 0.5 * paint_k, c[3]] } else if paint_k != 1.0 { [c[0] * paint_k, c[1] * paint_k, c[2] * paint_k, c[3]] } else { c };
    let asphalt_c = cx.asphalt_run(ri);
    let bends = cx.climbs(ri).then_some(hw);
    // The carriageway stops at each junction's mouth, where the pad takes
    // over, and the markings at the stop line (`junction::mouths`); a
    // ramp's at the point it is clear of the highway it joins.
    let [seg0, seg1] = run.end_segs;
    let (c0, m0) = cx.end_trim(run.start_node, seg0);
    let (c1, m1) = cx.end_trim(run.end_node, seg1);
    let cut = |a: f32, b: f32| if a == 0.0 && b == 0.0 { pts.clone() } else { trim(pts, a, b) };
    // The stretch of an arm over a neighbor at a sharp angle is drawn a
    // little under the neighbor's asphalt (no coplanar flicker; it shows only
    // where it runs out beside it) and unmarked.
    let run_len = path_length(pts);
    let [s0, s1] = strip_ends(cx, ri, pts, hw);
    // [r45-crew] (However short: a stretch of less than a meter was left out,
    // and half a meter of road was missing across the whole street.)
    let carriage = if s0 == 0.0 && s1 == 0.0 { pts.clone() } else { part(pts, s0, run_len - s1) };
    let marked = cut(m0.max(s0), m1.max(s1));
    if carriage.len() >= 2 {
        let cuts = [(s0 == 0.0).then(|| cx.joint_cut(ri, true)).flatten(), (s1 == 0.0).then(|| cx.joint_cut(ri, false)).flatten()];
        run_strip(g.part(Asphalt), &carriage, (-hw, hw), ASPHALT_Y, asphalt_c, cuts, bends);
    }
    for under in [part(pts, c0, s0.min(run_len)), part(pts, (run_len - s1).max(0.0), run_len - c1)] {
        if under.len() >= 2 {
            run_strip(g.part(Asphalt), &under, (-hw, hw), ASPHALT_Y - 0.03, asphalt_c, [None, None], bends);
        }
    }
    let paint = |g: &mut Geometry, line: &[Vec2], off: f32, w: f32, c: [f32; 4]| run_strip(g.part(Paint), line, (off - w * 0.5, off + w * 0.5), MARK_Y, c, [None, None], bends);
    // Round a ring only the outer edge line is broken at the arms.
    let ring_lines = if ring_out.is_some() { pts.clone() } else { marked.clone() };
    let turns = [true, false].map(|start| cx.inner_line_end(ri, start));
    for side in [-1.0f32, 1.0] {
        let line = if ring_out == Some(side) { &marked } else { &ring_lines };
        let [a, b] = turns.map(|t| t.filter(|t| t.0 == side).map_or(0.0, |t| t.1));
        let shorter = (a > 0.0 || b > 0.0).then(|| trim(line, a, b));
        let line = shorter.as_ref().unwrap_or(line);
        if line.len() >= 2 {
            paint(g, line, side * (hw - SHOULDER * 0.5), 0.18, fade(cx.edge_c));
        }
    }
    // [sc-street] Lane lines as German towns paint them (RMS): 3 m dashes
    // with 6 m gaps, and 6 m with 12 m gaps on a motorway (the German and
    // Austrian motorway pattern, BoMaVO 5; the MUTCD's is 3 m and 9 m).
    // They were 3 m and 4 m, no standard's.
    let (dash, gap) = if cx.roads.segment(run.first).is_motorway() { (6.0, 12.0) } else { (3.0, 6.0) };
    if ring_lines.len() >= 2 {
        for k in 1..(run.lanes_fwd + run.lanes_bwd) as u32 {
            let off = (k as f32 - total * 0.5) * LANE_WIDTH;
            let is_centre = run.lanes_fwd > 0 && run.lanes_bwd > 0 && k == run.lanes_bwd as u32;
            if is_centre {
                paint(g, &ring_lines, off + 0.18, 0.14, fade(cx.centre_c));
                paint(g, &ring_lines, off - 0.18, 0.14, fade(cx.centre_c));
            } else {
                let path = offset_path(&ring_lines, off);
                dashes_along(g.part(Paint), &path, 0.16, MARK_Y, dash, gap, fade(cx.divider_c));
            }
        }
        // One-way roads (ramps, highways, one-way streets) show which way
        // they run: an arrow in every lane every 45 m.
        if (run.lanes_fwd == 0) != (run.lanes_bwd == 0) {
            let forward = run.lanes_fwd > 0;
            for k in 0..(run.lanes_fwd + run.lanes_bwd) {
                let path = offset_path(&ring_lines, (k as f32 + 0.5 - total * 0.5) * LANE_WIDTH);
                travel_arrows(g.part(Paint), &path, forward, fade(cx.edge_c));
            }
        }
    }
}

/// How far from each end of run `ri` its own strip of asphalt begins: at a
/// junction's mouth, or where a ramp is clear of the highway it joins.
/// [sweep-visual] An arm meeting a neighbor at so sharp an angle that they
/// overlap past its first piece (a ramp drawn into a street) begins where it is
/// clear of it.
pub(super) fn strip_ends(cx: &StreetCtx, ri: usize, pts: &[Vec2], hw: f32) -> [f32; 2] {
    let run = &cx.runs[ri];
    if run.kind != RoadKind::Street {
        return [0.0; 2];
    }
    [(run.start_node, run.end_segs[0]), (run.end_node, run.end_segs[1])].map(|(node, seg)| {
        let at = cx.end_trim(node, seg).0;
        let Some(m) = cx.pad_mouths.get(&node.0).filter(|_| !cx.roads.segment(run.first).is_track()) else { return at };
        let rev: Vec<Vec2>;
        let path = if (node, seg) == (run.start_node, run.end_segs[0]) {
            pts
        } else {
            rev = pts.iter().rev().copied().collect();
            &rev
        };
        junction::strip_start(m, seg, path, hw, || cx.others_at(node, seg, false)).unwrap_or(at)
    })
}

/// A level strip along `pts` from `across.0` to `across.1` of it (as
/// `offset_path` counts it), its first and last edges cut along the line
/// through `cuts[0]` / `cuts[1]` (a point and a direction) where given. On a
/// run that climbs, `bends` is its carriageway's half width, and it is laid
/// so that it takes the run's heights all the way around each bend and out
/// to a cut end (`offset_bends`), either side of the middle on its own.
fn run_strip(m: &mut crate::mesh::MeshData, pts: &[Vec2], across: (f32, f32), y: f32, color: [f32; 4], cuts: [Option<(Vec2, Vec2)>; 2], bends: Option<f32>) {
    for StripEdges { l, r, .. } in strip_edges(pts, across, cuts, bends) {
        for i in 0..l.len().saturating_sub(1) {
            m.ground_polygon(&[l[i], l[i + 1], r[i + 1], r[i]], y, color);
        }
    }
}

/// The two edges of a strip along a way ([`run_strip`]), point by point, and
/// where in them the corner beside each of the way's points is.
pub(super) struct StripEdges {
    pub(super) l: Vec<Vec2>,
    pub(super) r: Vec<Vec2>,
    pub(super) corners: Vec<usize>,
}

/// The edges of what [`run_strip`] lays: one strip, or one on each side of the
/// way's middle.
pub(super) fn strip_edges(pts: &[Vec2], across: (f32, f32), cuts: [Option<(Vec2, Vec2)>; 2], bends: Option<f32>) -> Vec<StripEdges> {
    let bends = bends.filter(|_| cuts.iter().any(Option::is_some) || (0..pts.len()).any(|i| bend(pts, i).is_some()));
    let bent = bends.is_some();
    let halves = [(across.0, 0.0), (0.0, across.1)];
    let strips = if bent && across.0 < 0.0 && across.1 > 0.0 { &halves[..] } else { std::slice::from_ref(&across) };
    let edges = |&(lo, hi): &(f32, f32)| {
        let [(l, mut corners), (r, _)] = [lo, hi].map(|o| match bends {
            None => (offset_line(pts, o), (0..pts.len()).collect::<Vec<usize>>()),
            Some(hw) => offset_corners(pts, o, hw.copysign(lo + hi)),
        });
        let mut lines = [l, r];
        for (end, cut) in cuts.into_iter().enumerate() {
            let Some((at, w)) = cut else { continue };
            // Where the cut meets each edge, and how far past the end.
            let ends = [0, 1].map(|k| {
                let line = &lines[k];
                let n = line.len();
                let (p, q) = if end == 0 { (line[0], line[1]) } else { (line[n - 1], line[n - 2]) };
                let den = (p - q).perp_dot(w);
                let past = if den.abs() > 1e-6 { (at - p).perp_dot(w) / den } else { 0.0 };
                (p + (p - q) * past, past * p.distance(q))
            });
            let beyond = bent && ends.iter().any(|e| e.1 > 0.01);
            for (line, (p, _)) in lines.iter_mut().zip(ends) {
                let last = line.len() - 1;
                match (beyond, end) {
                    (true, 0) => line.insert(0, p),
                    (true, _) => line.push(p),
                    (false, 0) => line[0] = p,
                    (false, _) => line[last] = p,
                }
            }
            // (The strip's ends stay the corners of the way's ends.)
            let k = corners.len();
            match (beyond, end) {
                (true, 0) => corners.iter_mut().skip(1).for_each(|c| *c += 1),
                (true, _) if k > 0 => corners[k - 1] += 1,
                _ => {}
            }
        }
        let [l, r] = lines;
        StripEdges { l, r, corners }
    };
    strips.iter().map(edges).collect()
}

/// [sc-street] Mounting height of a highway's lighting columns: 12 m, the
/// middle of the 10-15 m columns motorways are lit from (BS 5489-1 practice;
/// National Highways' 10, 12 and 15 m columns). It was 9 m, a street's.
const HIGHWAY_LAMP_H: f32 = 12.0;
/// [sc-street] A street's lighting columns: 7 m, within the 4-10 m urban
/// columns of EN 13201 practice (6-8 m on a city street), spaced 28 m
/// staggered (about 4x the mounting height).
const STREET_LAMP_H: f32 = 7.0;
/// [sc-street] Wooden distribution poles: 35-40 ft (10.7-12.2 m) poles set
/// 10% of their length + 2 ft deep (the usual utility setting rule) stand
/// 8.9-10.4 m out of the ground; a 40 ft class 4 pole (ANSI O5.1 classes)
/// is 21 in round at the top (0.17 m through) and 33.5 in 6 ft from the
/// butt (0.27 m). Each pole
/// draws its height from that range. It was a fixed 8.5 m, 0.24 m at the top.
const POLE_H: std::ops::Range<f32> = 8.9..10.4;
/// [sc-street] An 8 ft (2.4 m) crossarm, the standard three-wire arm.
const CROSSARM: f32 = 2.4;
/// [r42-bridges] The longest span of overhead wire between two poles, m.
const WIRE_MAX: f32 = 90.0;

/// A highway's or ramp's edges: a low barrier each side (broken where it
/// would stand on or right beside another motorway's lanes at its height, or
/// on a street's, and following a taper's edge), and lamps alternating sides.
pub(super) fn draw_hard_shoulders(cx: &StreetCtx, g: &mut Geometry, ri: usize, run: &Run, pts: &[Vec2], walk: &[Vec2], hw: f32) {
    let (pal, roads) = (cx.pal, cx.roads);
    let seg = roads.segment(run.first);
    // [r45-raised] Past an exit the highway's barriers run on: both stopped a
    // junction's width before it and began again as far behind it.
    let past = |n: NodeId| seg.is_highway() && cx.gores.contains_key(&n.0);
    let back = |n: NodeId| if past(n) { 0.0 } else { cx.node_r(n) + 0.6 };
    let edges = trim(pts, back(run.start_node), back(run.end_node));
    let barrier = rgba(mul(pal.concrete(0), 0.8));
    // Where a ramp runs beside the carriageway to merge or diverge,
    // neither barrier stands between them: a barrier stops where it
    // would be on (or right beside) another motorway's lanes.
    let mine = |sid: SegmentId| {
        let s = roads.segment(sid);
        run.nodes.contains(&s.a) && run.nodes.contains(&s.b) || s.is_highway() && [s.a, s.b].iter().any(|&n| (n == run.start_node || n == run.end_node) && past(n))
    };
    // Only a way at this one's height counts: a tunnel (or any way
    // passing well under or over) is not beside it, and the
    // barrier used to stop exactly where a tunnel ramp ran beneath.
    // The run's own height comes from its binned profile (`lifts`),
    // inner samples and all: a list of node heights against the
    // run's points read the first node's height everywhere.
    // Along a taper at either end the barrier follows its edge
    // (`lane_taper`), not the narrower road's.
    let in_taper = |p: Vec2| {
        cx.tapers.iter().filter(|t| t.1 == ri).any(|(_, _, path, h0, _)| {
            let total = path_length(path);
            let mut acc = 0.0;
            path.windows(2).any(|w| {
                let (t, q) = nd_sim::roads::project_on_segment(p, w[0], w[1]);
                let along = acc + w[0].distance(w[1]) * t;
                acc += w[0].distance(w[1]);
                along < total - 0.3 && q.distance(p) < h0 + 1.0
            })
        })
    };
    // [r45-raised] Nor on the lane that widens out from the one into the other,
    // however far the two are apart in height by there, or buried in the paved
    // gore as it climbs to the higher one (at its outer face).
    let joins: Vec<_> = run.nodes.iter().filter_map(|&n| cx.gores.get(&n.0).and_then(|&(ramp, _)| Some((n, ramp, gore_lines(roads, n, ramp)?)))).collect();
    let in_join = |p: Vec2| {
        joins.iter().any(|(n, ramp, gl)| {
            let ramps = cx.arm_run.get(&(n.0, ramp.0)) == Some(&ri);
            gl.widening(p, ramps) || !ramps && gl.in_gore(p) && gore_z(cx, *n, gl, *ramp)(p + gl.nh * 0.2) > cx.run_z(ri, p) + 0.2
        })
    };
    // On the outside of an exit the two barriers are one line: the highway's
    // runs until the ramp's asphalt has it, and there the ramp's begins (each
    // stopped a meter short of the other's road, 5 m of open edge).
    let outside = |p: Vec2, o: SegmentId| {
        joins.iter().any(|(n, ramp, gl)| {
            let theirs = if seg.is_highway() { o == *ramp } else { roads.segment(o).is_highway() && [roads.segment(o).a, roads.segment(o).b].contains(n) };
            theirs && (p - gl.at).dot(gl.nr) < 0.0
        })
    };
    let blocked = |p: Vec2| {
        in_taper(p) || in_join(p) || roads.segments_in_box(p - Vec2::splat(30.0), p + Vec2::splat(30.0)).any(|o| {
            let os = roads.segment(o);
            if mine(o) || !os.is_street() || os.tunnel != seg.tunnel {
                return false;
            }
            let (a, b) = roads.segment_points(o);
            let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
            let oz = nd_sim::landscape::way_height(roads, cx.heights, cx.inp.inner, o, t);
            // [r45-crew] A street that leaves the junction beside it at a sharp
            // angle counts as well: the barrier ran across its mouth.
            let street = !(os.is_motorway() || os.ring);
            q.distance(p) < os.half_width() + if street || outside(p, o) { 0.2 } else { 1.2 } && (oz - cx.run_z(ri, p)).abs() < 2.5
        })
    };
    for side in [-1.0f32, 1.0] {
        let line = offset_line(&edges, side * (hw + 0.2));
        let along = Polyline::new(&line);
        let len = path_length(&line);
        let steps = (len / 2.0).ceil().max(1.0) as usize;
        let at = |s: f32| along.at(s).0;
        // Where it ends between a free spot and a blocked one, to 3 cm.
        let end = |free: f32, shut: f32| {
            let (free, _) = (0..6).fold((free, shut), |(free, shut), _| {
                let mid = (free + shut) * 0.5;
                if blocked(at(mid)) { (free, mid) } else { (mid, shut) }
            });
            at(free)
        };
        let mut pieces: Vec<Vec<Vec2>> = vec![Vec::new()];
        let mut last: Option<(f32, bool)> = None;
        for k in 0..=steps {
            let s = len * k as f32 / steps as f32;
            let free = !blocked(at(s));
            match last {
                Some((before, false)) if free => pieces.push(vec![end(s, before)]),
                Some((before, true)) if !free => pieces.last_mut().into_iter().for_each(|p| p.push(end(before, s))),
                _ => {}
            }
            if free {
                pieces.last_mut().into_iter().for_each(|p| p.push(at(s)));
            }
            last = Some((s, free));
        }
        for mut piece in pieces {
            piece.dedup_by(|b, a| b.distance(*a) < 0.05);
            if piece.len() >= 2 {
                g.part(Concrete).path_box(&piece, 0.0, 0.4, 0.0, 0.8, barrier);
            }
        }
    }
    let walk_line = Polyline::new(walk);
    let len = path_length(walk);
    let mut s = 10.0;
    let mut side = 1.0;
    while s < len - 4.0 {
        let (p, d) = walk_line.at(s);
        let right = Vec2::new(-d.y, d.x);
        // Not on the lanes of a ramp running alongside to merge.
        let q = p + right * side * (hw + 0.5);
        if !cx.on_carriageway(q, cx.run_z(ri, q)) && !cx.under_deck(ri, q, 0.8, HIGHWAY_LAMP_H + 2.0) {
            lamp_post_world(g, q, HIGHWAY_LAMP_H, pal.street_lamp);
        }
        s += 40.0;
        side = -side;
    }
}

/// How far from one end of run `ri` (its `start`, or not) the curb and
/// sidewalk on `side` of it begin, and where they would have but for a ramp
/// they wait for. Without a corner of its own, a curb stays back until it is
/// clear of the junction's other arms; at a dead end it runs to the end, where
/// `cul_de_sac` closes it.
pub(super) fn kerb_end(cx: &StreetCtx, ri: usize, pts: &[Vec2], hw: f32, side: f32, start: bool) -> (f32, Option<f32>) {
    let run = &cx.runs[ri];
    let node = if start { run.start_node } else { run.end_node };
    if cx.dead_end(node) {
        return (0.0, None);
    }
    // [sweep-visual] Past a ramp or highway joined at a sharp angle (which has
    // no sidewalk or corner of its own on this side) the curb and sidewalk wait
    // until they are clear of its carriageway, however far around its bends
    // that is.
    let seg = run.end_segs[!start as usize];
    let corner = cx.corners.trims.get(&(ri, start, side > 0.0)).copied();
    let ramps = cx.others_at(node, seg, true);
    let clear = if ramps.is_empty() {
        0.0
    } else {
        let (path, sgn) = if start { (pts.to_vec(), side) } else { (pts.iter().rev().copied().collect::<Vec<_>>(), -side) };
        let (from, len, edges) = (cx.node_r(node), path_length(&path), [sgn * hw, sgn * (hw + SIDEWALK)]);
        // [r46-tables] It goes on from its corner where the corner is out of their
        // lanes already (the ramp is on the arm's other side): waiting for the last
        // of its shoulder as well left a slit of a meter right across the sidewalk.
        let lanes = || ramps.iter().map(|(way, half)| (way.clone(), half - SHOULDER * 0.5)).collect::<Vec<_>>();
        if corner.is_some_and(|e| clears(&path, e, e, &edges, &lanes()).is_some()) {
            0.0
        } else {
            // [r45-crew] Where it never is, there is none: looked for along half the
            // street only, the sidewalk of a highway's short exit began at the
            // junction after all and lay across the highway's lanes.
            clears(&path, from, len, &edges, &ramps).map_or(len, |c| if c > from { c } else { 0.0 })
        }
    };
    let e = match corner {
        Some(e) => e,
        // (The inside of a traffic circle runs on around.)
        None if cx.ring_out(ri, pts, hw).is_some_and(|out| out != side) => 0.0,
        None => {
            // The run's +1 side is counter-clockwise of the way out where it
            // starts here, clockwise where it ends.
            let ccw = (side > 0.0) == start;
            (cx.node_r(node) + 0.6).max(seg.map_or(0.0, |s| junction::kerb_clearance(cx.pad_mouths.get(&node.0).map(|v| v.as_slice()).unwrap_or(&[]), s, ccw)))
        }
    };
    (e.max(clear), (clear > e).then_some(e))
}

/// A street's kerbs and pavements, each side to its own corners (or, past
/// a ramp joined at a sharp angle, until clear of it), dropped wherever a
/// crosswalk meets them. Returns where each side's kerb begins and ends
/// (set-backs from the run's two ends), -1 side first.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_kerbs(cx: &StreetCtx, g: &mut Geometry, ri: usize, run: &Run, pts: &Vec<Vec2>, hw: f32, (t0, t1): (f32, f32)) -> [(f32, f32); 2] {
    let roads = cx.roads;
    let run_cuts: Vec<Cut> = run.nodes.windows(2).filter_map(|w| segment_between(roads, w[0], w[1])).flat_map(|s| cx.cuts.get(&s.0).into_iter().flatten().copied()).collect();
    // Where each side's kerb and pavement begin and end (along the run).
    let mut kerb_ends = [(t0, t1); 2];
    // [r12-grime] The pavements wear with the street's land value.
    let base = cx.kerb_cols_kit(cx.kit(ri));
    let cols = KerbColours { grime: cx.worth[ri].grime().max(cx.kit(ri).map_or(0.0, |k| k.grime)), ..base };
    for side in [-1.0f32, 1.0] {
        let [(e0, held0), (e1, held1)] = [true, false].map(|start| kerb_end(cx, ri, pts, hw, side, start));
        kerb_ends[(side > 0.0) as usize] = (e0, e1);
        // [sweep-visual] Where the kerb waits for a ramp to clear, the
        // stretch the pavement would have taken is surfaced like the
        // junction (under the ramp's own asphalt), not left bare.
        let total = path_length(pts);
        for (start, held, e) in [(true, held0, e0), (false, held1, e1)] {
            let Some(h) = held else { continue };
            let band = if start { part(pts, h, e.min(total)) } else { part(pts, (total - e).max(0.0), total - h) };
            if band.len() >= 2 {
                let across = if side > 0.0 { (hw, hw + SIDEWALK) } else { (-hw - SIDEWALK, -hw) };
                run_strip(g.part(Asphalt), &band, across, ASPHALT_Y - 0.03, cx.asphalt_c, [None, None], cx.climbs(ri).then_some(hw));
            }
        }
        // [r45-crew] (However short: between two corners that left less than a
        // meter, a slit ran right across the sidewalk.)
        let line = part(pts, e0, total - e1);
        if line.len() >= 2 {
            let [face, out] = cx.curb(ri, &line, side * hw);
            kerb_ribbon(g, &face, Some(Ways::of(&out)), side, SIDEWALK, true, true, &run_cuts, &cols);
        }
    }
    kerb_ends
}

/// [sc-nature] A street tree's trunk from the kerb face, and its crown's
/// widest radius (crown 5 m across; it is cut back further where the
/// facades are close, see `climate::street_crown`).
pub(super) const TREE_KERB: f32 = 1.1;
pub(super) const STREET_CROWN_MAX: f32 = 2.5;

/// Furniture by arc length along a street's pavements, none of it standing
/// in another street's lanes or past its kerbs: lamps, trees on dear
/// streets, wooden poles and wires on cheap ones, bins, benches, kiosks and
/// phone boxes.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_furniture(cx: &StreetCtx, g: &mut Geometry, dress: &mut super::kit::StreetDressing, ri: usize, run: &Run, pts: &[Vec2], walk: &[Vec2], hw: f32, (t0, _t1): (f32, f32), kerb_ends: [(f32, f32); 2], rng: &mut impl Rng) {
    let (pal, roads) = (cx.pal, cx.roads);
    let walk_line = Polyline::new(walk);
    let len = path_length(walk);
    let lamp_off = hw + 0.95;
    let back_off = hw + SIDEWALK - 0.7;
    let at = |s: f32, side: f32, off: f32| {
        let (p, d) = walk_line.at(s);
        let right = Vec2::new(-d.y, d.x);
        (p + right * side * off, d, right)
    };
    let free = |p: Vec2| !cx.on_carriageway(p, cx.run_z(ri, p));
    // [r19-feat3] (QA3-5) Bike racks near this run: no furniture in them
    // (a lamp, tree or bin among the parked bikes), nor on the tracks.
    let keep: Vec<super::KeepClear> = {
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for p in walk {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let reach = hw + SIDEWALK + 6.0;
        cx.inp.keep_clear.iter().chain(&cx.trains).copied().filter(|k| k.a.max(k.b).cmpge(lo - reach).all() && k.a.min(k.b).cmple(hi + reach).all()).collect()
    };
    let clear = |p: Vec2, margin: f32| super::clear_of(&keep, p, margin);
    // On that side's pavement, not out on a junction's asphalt where
    // the kerb starts further along (a fork's wedge).
    let run_len = path_length(pts);
    let kerbed_by = |s: f32, side: f32, m: f32| {
        let (e0, e1) = kerb_ends[(side > 0.0) as usize];
        t0 + s >= e0 + m && t0 + s <= run_len - e1 - m
    };
    let kerbed = |s: f32, side: f32| kerbed_by(s, side, 0.8);
    let mut lamp_ts: Vec<(f32, f32)> = Vec::new();
    // [r25-walled] A street kit's own lamps, wires, clutter and puddles.
    let (kit, worth) = (cx.kit(ri), cx.worth[ri]);
    if let Some(kit) = kit {
        let at_dyn = |s: f32, side: f32, off: f32| at(s, side, off);
        let ok_lamp = |p: Vec2, s: f32, side: f32| free(p) && kerbed(s, side) && clear(p, 0.4) && !cx.under_deck(ri, p, 0.8, 9.0);
        lamp_ts = super::kit::kit_lamps(kit, g, dress, len, &at_dyn, &ok_lamp, hw);
        let ok_any = |p: Vec2, s: f32, side: f32| free(p) && kerbed(s, side) && clear(p, 0.6) && !cx.under_deck(ri, p, 1.0, 12.0) && !lamp_ts.iter().any(|(lt, ls)| *ls == side && (lt - s).abs() < 1.5);
        let seed = cx.inp.seed ^ (run.first.0 as u64).wrapping_mul(0x9E37_79B9);
        let lift = cx.lifts.get(ri).and_then(Option::as_ref);
        let hf = |p: Vec2| lift.map_or(0.0, |l| l.height(p));
        super::kit::dress_run(kit, dress, walk, hw, seed, &at_dyn, &ok_any, lift.map(|_| &hf as &dyn Fn(Vec2) -> f32));
        // A gate where the street enters the district: an end whose
        // junction has a street of another kit (or none).
        if let Some(gk) = kit.gate {
            for (start, node) in [(true, run.start_node), (false, run.end_node)] {
                let entry = roads.node(node).segments.iter().any(|sg| {
                    let seg = roads.segment(*sg);
                    seg.alive && seg.is_street() && Some(*sg) != run.end_segs[if start { 0 } else { 1 }] && cx.arm_run.get(&(node.0, sg.0)).is_some_and(|&o| cx.kit(o).map(|k| k.story) != Some(kit.story))
                });
                if entry && len > 30.0 {
                    let s = if start { 5.0 } else { len - 5.0 };
                    let (p, d) = walk_line.at(s);
                    super::kit::gate(g, gk, p, d, hw, seed ^ node.0 as u64);
                }
            }
        }
    }
    let mut s = 6.0;
    let mut side = 1.0;
    while kit.is_none() && s < len - 4.0 {
        let (p, _, _) = at(s, side, lamp_off);
        if free(p) && kerbed(s, side) && clear(p, 0.4) && !cx.under_deck(ri, p, 0.8, 9.0) {
            lamp_post_world(g, p, STREET_LAMP_H, pal.street_lamp);
            lamp_ts.push((s, side));
        }
        s += 28.0;
        side = -side;
    }
    // [r19-flags] Flag 30: a raised way (viaduct, bridge, the raised end
    // of a ramp) has no soil: no street trees on it.
    let raised_at = |p: Vec2| {
        run.nodes.windows(2).filter_map(|w| segment_between(roads, w[0], w[1])).any(|sid| {
            let sg = roads.segment(sid);
            let (a, b) = roads.segment_points(sid);
            let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
            let level = roads.node(sg.a).level * (1.0 - t) + roads.node(sg.b).level * t;
            q.distance(p) < hw + SIDEWALK + 0.5 && (sg.bridge || sg.viaduct || level > 1.5)
        })
    };
    // [sc-nature] Street trees stand in the kerb-side furniture zone
    // (NACTO Urban Street Design Guide), trunk 1.1 m from the kerb face in
    // a 1 m square pit 0.6 m from the kerb (crown 0.45-0.6 m clear of the
    // carriageway edge, county highway guidance), leaving 1.6 m of
    // footway (DfT Inclusive Mobility 2021: 1.5 m minimum past an
    // obstacle). They stood 0.7 m from the lot line, crowns in the
    // facades. The nearest facade a style draws stands 0.3 m inside the lot.
    let tree_off = hw + TREE_KERB;
    let tree_facade = SIDEWALK + 0.3 - TREE_KERB;
    let mut tree_ts: Vec<(f32, f32)> = Vec::new();
    if worth.trees && kit.is_none_or(|k| k.trees) {
        let mut s = 4.0;
        while s < len - 3.0 {
            for side in [-1.0f32, 1.0] {
                // Lamps between the trees: a lamp head at least a crown's
                // radius plus 1 m from the trunk (it was 3 m, the 7 m
                // lamp's head inside a 4 m crown).
                if lamp_ts.iter().any(|(lt, ls)| *ls == side && (lt - s).abs() < STREET_CROWN_MAX + 1.0) {
                    continue;
                }
                let (p, d, right) = at(s, side, tree_off);
                // No tree under another way's deck: it would grow through it.
                // Crowns clear of the corners' signal posts and heads: a
                // crown's radius plus 1 m back from where the kerb ends.
                if !free(p) || !kerbed_by(s, side, STREET_CROWN_MAX + 1.0) || !clear(p, 1.2) || cx.under_deck(ri, p, 6.0, 14.0) || raised_at(p) {
                    continue;
                }
                g.part(Concrete).boxed(Vec3::new(p.x, KERB_H + 0.2, p.y), Vec3::new(1.0, 0.4, 1.0), d.y.atan2(d.x), rgba(mul(pal.paving, 1.1)));
                // [sc-nature] [tree-size] A grown street tree: 9-12 m tall
                // (street trees 15-30 years old, 7-12 m: USDA Urban Tree
                // Database, McPherson et al. 2016: London plane, maples,
                // lindens, pears; the upper part of the range, as a crown
                // lifted 5.2 m over the road needs), crown up to 5 m
                // across, cut back 1 m from the facades and lifted over the
                // carriageway (`climate::street_tree`). Was 5-7 m with a
                // 3 m crown at the lot line.
                crate::trees::street_tree(g, pal, p, right * side, rng.random_range(9.0..12.0), rng.random_range(2.0..STREET_CROWN_MAX), TREE_KERB, tree_facade, mul(pal.foliage, rng.random_range(0.85..1.15)));
                tree_ts.push((s, side));
            }
            // [r43-land] A crown's width and a half apart (it was 13-16 m):
            // the crowns of a street of trees nearly touch.
            s += 8.5 + rng.random_range(0.0..2.5);
        }
    }
    if worth.poles && kit.is_none_or(|k| k.plain_poles) {
        let mut prev: Option<Vec3> = None;
        let mut s = 2.0;
        while s < len - 1.0 {
            let (p, d, right) = at(s, -1.0, back_off);
            // Wooden poles stand in the ground, not on a bridge's or
            // viaduct's deck; the wires span it to the next pole.
            let on_deck = run.nodes.windows(2).filter_map(|w| segment_between(roads, w[0], w[1])).any(|sid| {
                let sg = roads.segment(sid);
                let (a, b) = roads.segment_points(sid);
                (sg.bridge || sg.viaduct) && nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < hw + SIDEWALK + 0.5
            });
            if !free(p) || !kerbed(s, -1.0) || !clear(p, 0.4) || on_deck || cx.under_deck(ri, p, 1.0, 10.0) {
                s += 32.0;
                continue;
            }
            // Seeded by where the pole stands (no draw from `rng`: the
            // furniture after it keeps its places).
            let h = POLE_H.start + (POLE_H.end - POLE_H.start) * nd_sim::hash::mix01(p.x.to_bits() as u64, p.y.to_bits() as u64);
            g.part(Wood).cylinder(p, 0.135, 0.085, 0.0, h, 6, rgba(pal.bark));
            g.part(Wood).boxed(Vec3::new(p.x, h - 0.5, p.y), Vec3::new(0.09, 0.11, CROSSARM), d.y.atan2(d.x), rgba(pal.bark));
            let top = Vec3::new(p.x, h - 0.3, p.y);
            // [r42-bridges] No wire hangs across a long bridge from bank to bank.
            if let Some(q) = prev.filter(|q| q.distance(top) < WIRE_MAX) {
                for dz in [-1.0f32, 0.0, 1.0] {
                    let off = Vec3::new(right.x, 0.0, right.y) * dz;
                    g.part(Matte).wire(q + off, top + off, 0.8, 0.035, rgba(DARK));
                }
            }
            if rng.random_bool(0.3) {
                g.part(Metal).boxed(Vec3::new(p.x, h - 2.0, p.y) + Vec3::new(right.x, 0.0, right.y) * 0.35, Vec3::new(0.5, 0.9, 0.5), 0.0, rgba(mul(pal.steel, 0.6)));
            }
            prev = Some(top);
            s += 32.0;
        }
    }
    // [r15-polish] Kiosks and phone boxes stand in the kerb strip (lamps'
    // line), clear of the lamps themselves.
    let kerb_strip = hw + 0.75;
    let near_lamp = |s: f32, side: f32| lamp_ts.iter().any(|(lt, ls)| *ls == side && (lt - s).abs() < 2.5);
    let mut s = 10.0 + rng.random_range(0.0..8.0);
    while s < len - 6.0 {
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let (p, d, right) = at(s, side, hw + 1.2);
        let pick = rng.random_range(0..6);
        // [r19-feat3] Clear of racks wherever the piece would stand (the
        // kerb strip, mid-footway or the back).
        let racked = !clear(p, 0.8) || !clear(at(s, side, back_off).0, 1.0) || !clear(at(s, side, kerb_strip).0, 1.0);
        // [sc-nature] Not in a tree pit (the trees moved to the kerb zone).
        let pitted = tree_ts.iter().any(|(tt, ts)| *ts == side && (tt - s).abs() < 1.6);
        if !free(p) || !free(at(s, side, back_off).0) || !kerbed(s, side) || racked || pitted {
            s += 22.0 + rng.random_range(0.0..20.0);
            continue;
        }
        match pick {
            0 | 1 => bin_world(g, p, mul(pal.metal_paint(0), 0.9)),
            2 if worth.benches => {
                let (bp, _, _) = at(s, side, back_off);
                bench_world(g, bp, d.y.atan2(d.x) + if side > 0.0 { std::f32::consts::PI } else { 0.0 }, pal.wood, CHARCOAL);
            }
            // [r15-polish] A kiosk in the kerb strip with the lamps, not
            // mid-footway: it stood 0.95-1.85 m in from the kerb of a
            // 3.2 m pavement as a bare 2.4 m box of ribbed metal, which
            // read as an upright corrugated panel in the way (Pylon
            // Boulevard). Now 0.35-1.15 m in, clear of the lamps: painted
            // panel with a roof, its lit hatch and counter facing the walkers.
            3 if worth.kiosks && !near_lamp(s, side) => {
                let (kp, _, _) = at(s, side, kerb_strip);
                let yaw = d.y.atan2(d.x);
                let body = pal.metal_paint(2);
                g.part(Panel).boxed(Vec3::new(kp.x, 1.1, kp.y), Vec3::new(1.2, 2.2, 0.8), yaw, rgba(body));
                g.part(Panel).boxed(Vec3::new(kp.x, 2.26, kp.y), Vec3::new(1.4, 0.12, 1.0), yaw, rgba(mul(body, 0.6)));
                let inward = right * side;
                let face = kp + inward * 0.41;
                let out = Vec3::new(inward.x, 0.0, inward.y);
                g.part(Glow).decal(Vec3::new(face.x, 1.45, face.y), Vec3::new(d.x, 0.0, d.y), Vec3::Y, 0.8, 0.6, out, rgba(mul(pal.led(1), 0.5)));
                g.part(Panel).boxed(Vec3::new(face.x, 1.05, face.y), Vec3::new(1.0, 0.06, 0.25), yaw, rgba(mul(body, 0.8)));
            }
            4 if len > 80.0 && !near_lamp(s, side) => {
                // A phone box where a shelter used to stand at random;
                // shelters now mark real bus stops. [r15-polish] In the
                // kerb strip too, not in the middle of the footway.
                let (sp, d, _) = at(s, side, kerb_strip);
                let yaw = d.y.atan2(d.x);
                g.part(Glass).boxed(Vec3::new(sp.x, 1.2, sp.y), Vec3::new(1.0, 2.4, 1.0), yaw, rgba(pal.glass(0)));
                g.part(Panel).boxed(Vec3::new(sp.x, 2.45, sp.y), Vec3::new(1.1, 0.1, 1.1), yaw, rgba(mul(pal.steel, 0.8)));
            }
            _ => {}
        }
        s += 22.0 + rng.random_range(0.0..20.0);
    }
}

/// The inner edge of a roundabout: a low, mountable cobbled apron on the
/// shoulder inside the ring lanes, for long vehicles to cut over. Behind it the
/// circle has a sidewalk as it has around its outside, and the middle is land
/// like any other. [r45-pads] Along the ring's own line and at its height,
/// piece by piece as its asphalt (flag 34, Alder Circus, 13 m around its ring on
/// a hillside: at one height it floated over the low side and sank into the high
/// side, and on a circle of its own it stood apart from the ring's pieces).
pub(super) fn draw_roundabout_aprons(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    for &k in it.rings.iter().filter(|_| cx.inp.layer != StreetLayer::Underground) {
        let inside = nd_sim::roads::WaySpec::ring(cx.roads.rings[k].lanes).widths().lanes + SHOULDER * 0.5;
        for ri in (0..cx.runs.len()).filter(|&ri| cx.roads.ring_of_segment(cx.runs[ri].first) == Some(k)) {
            let (from, path) = (marks(g), cx.path(ri));
            let Some(out) = cx.ring_out(ri, &path, inside) else { continue };
            // [r45-crew] (Open where a street joins from the middle.)
            let run = &cx.runs[ri];
            let len = path_length(&path);
            let [e0, e1] = [true, false].map(|start| {
                let node = if start { run.start_node } else { run.end_node };
                let middle = cx.roads.rings[k].center - cx.roads.node(node).pos;
                let joins: Vec<SegmentId> = cx.roads.streets_at(node).filter(|&s| cx.roads.ring_of_segment(s) != Some(k) && cx.roads.away_dir(s, node).dot(middle) > 0.0).collect();
                let beside = junction::arms_beside(cx.roads, cx.runs, &cx.arm_run, node, &joins, None, false);
                let (line, side) = if start { (path.clone(), -out) } else { (path.iter().rev().copied().collect(), out) };
                clears(&line, 0.0, len, &[side * inside, side * (inside + SHOULDER)], &beside).unwrap_or(len)
            });
            let path = part(&path, e0, len - e1);
            if path.len() < 2 {
                continue;
            }
            g.part(Paving).path_box(&path, -out * inside, SHOULDER - 0.2, 0.0, ASPHALT_Y + 0.06, rgba(mul(cx.pal.paving, 0.85)));
            if !cx.heights.is_empty() {
                lift_since(g, &from, |p| cx.run_z(ri, p));
            }
        }
    }
}

/// Junction pads, crossings and stop lines (bends need none), each at its
/// node's height.
pub(super) fn draw_nodes(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    for (k, &i) in it.nodes.iter().enumerate() {
        if k % 64 == 63 && cx.halted() {
            return;
        }
        let nid = NodeId(i);
        let node = cx.roads.node(nid);
        let from = (!cx.heights.is_empty()).then(|| (marks(g), cx.node_z(nid)));
        draw_node(cx, g, nid, node);
        if let Some((from, z)) = from {
            if z != 0.0 {
                lift_since(g, &from, |_| z);
            }
        }
    }
}

pub(super) fn draw_node(cx: &StreetCtx, g: &mut Geometry, nid: NodeId, node: &nd_sim::roads::Node) {
    let (pal, roads) = (cx.pal, cx.roads);
    if !cx.inp.layer.keeps(tunnel_node(roads, nid)) {
        return;
    }
    let alive: Vec<SegmentId> = node.segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_street()).collect();
    let paths_here = node.segments.iter().filter(|&&s| roads.segment(s).alive && roads.segment(s).kind == RoadKind::Path).count();
    let rails_here: Vec<SegmentId> = node.segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_rail()).collect();
    // [r41-rail] A branch's switch off a double line: its crossover.
    if rails_here.len() >= 3 {
        switch_crossover(g, pal, roads, nid);
    }
    if !alive.is_empty() && !rails_here.is_empty() {
        level_crossing(g, pal, roads, nid, node.pos, &alive, &rails_here);
        return;
    }
    // [pt-visual] A footpath over the track, no street.
    if alive.is_empty() && paths_here > 0 && !rails_here.is_empty() {
        let paths: Vec<SegmentId> = node.segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).kind == RoadKind::Path).collect();
        let z = cx.node_z(nid);
        // (A path goes on over the track: the crossing lies within its run, not at the end of one.)
        let run_of = |arm: SegmentId| {
            let far = oriented(roads, arm, nid).0;
            cx.runs.iter().position(|r| r.nodes.windows(2).any(|w| w == [nid, far] || w == [far, nid]))
        };
        let on: Vec<(SegmentId, Option<usize>)> = paths.iter().map(|&p| (p, run_of(p))).collect();
        path_rail_crossing(g, pal, roads, node.pos, &paths, &rails_here, |arm, p| on.iter().find(|o| o.0 == arm).and_then(|o| o.1).map_or(0.0, |ri| cx.run_z(ri, p) - z));
        return;
    }
    if alive.len() == 2 && paths_here > 0 {
        // A path crossing a street: zebra across the carriageway (none
        // where a footbridge replaced it).
        if crosswalk_closed(cx.inp.closed, node.pos) {
            return;
        }
        // [walk-crossings] Not on a roundabout's own lanes: a path meeting
        // the ring is crossed unmarked there (`nd_sim::walk`), and a zebra
        // painted over the ring at the node lay across its island (G20).
        if roads.ring_of_node(nid).is_some() {
            return;
        }
        let seg = roads.segment(alive[0]);
        let (a, b) = roads.segment_points(alive[0]);
        let d = (b - a).normalize_or_zero();
        zebra(g, pal, node.pos - d * 1.3, node.pos + d * 1.3, Vec2::new(-d.y, d.x), seg.half_width(), |_| false);
        return;
    }
    if alive.len() == 2 {
        // Where a road carries on with fewer or more lanes (a ramp onto
        // a highway's end, a street that widens), the carriageway
        // narrows over a taper instead of stepping at the joint.
        if let Some((_, ri, path, hw0, hw1)) = cx.tapers.iter().find(|t| t.0 == nid) {
            let (ri, hw0, hw1) = (*ri, *hw0, *hw1);
            let from = marks(g);
            let motorway = alive.iter().any(|&s| roads.segment(s).is_motorway());
            lane_taper(g, path, hw0, hw1, cx.asphalt_c, cx.edge_c, motorway.then(|| rgba(mul(pal.concrete(0), 0.8))));
            if !cx.lifts.is_empty() {
                // On the narrower run's profile (the node pass adds the
                // node's height to all it draws).
                let z0 = cx.node_z(nid);
                lift_since(g, &from, |p| cx.run_z(ri, p) - z0);
            }
        }
        return;
    }
    if alive.is_empty() {
        return;
    }
    // A ramp meeting a highway: a taper and a hatched gore instead of a
    // junction pad, crossings and stop lines.
    if let Some(ramp) = gore_ramp(roads, nid) {
        let Some(gl) = gore_lines(roads, nid, ramp) else { return };
        let along = cx.arm_run.get(&(nid.0, gl.carriageway.0)).copied();
        // Bright paint, as the lane arrows: the hatching is the one
        // marking that tells a driver where not to be.
        let (from, v, ix) = (marks(g), g.get(Asphalt).positions.len(), g.get(Asphalt).indices.len());
        let (z, z0) = (gore_z(cx, nid, &gl, ramp), cx.node_z(nid));
        ramp_gore(g, &gl, &z, cx.asphalt_c, rgba(mul(pal.lane_marker, 1.25)));
        // (The node pass adds the node's own height.)
        lift_since(g, &from, |p| z(p) - z0);
        // In the same asphalt as the carriageway it widens out of (a
        // highway out of town is worn; the gore was a pale patch on it).
        if along.is_some_and(|ri| cx.worth[ri].worn) {
            weather_tail(g, vec![(Asphalt, v, ix)]);
        }
        return;
    }
    let Some(arms) = cx.pad_mouths.get(&nid.0) else { return };
    draw_pad(cx, g, nid, node, arms);
    draw_arm_marks(cx, g, nid, arms);
}

/// The heights of a ramp's gore at `node`: from the carriageway's to the
/// ramp's. [r44-bends] It lay level at the node's, 60 m of asphalt and
/// hatching, while both roads climbed away beside it.
pub(super) fn gore_z<'c>(cx: &'c StreetCtx, node: NodeId, gl: &'c GoreLines, ramp: SegmentId) -> impl Fn(Vec2) -> f32 + use<'c> {
    let runs = [gl.carriageway, ramp].map(|s| cx.arm_run.get(&(node.0, s.0)).copied());
    move |p| match runs {
        [Some(along), Some(own)] if !cx.lifts.is_empty() => {
            let (a, b) = (cx.run_z(along, p), cx.run_z(own, p));
            a + (b - a) * gl.ramp_share(p)
        }
        _ => cx.node_z(node),
    }
}

/// A junction's pad: its middle, and lines around that from the inside out, each
/// of as many points, the last of them its edge.
pub(super) struct Pad {
    pub middle: Vec3,
    pub rings: Vec<Vec<Vec3>>,
}

impl Pad {
    pub fn edge(&self) -> &[Vec3] {
        &self.rings[self.rings.len() - 1]
    }

    /// The triangles it is made of.
    pub fn faces(&self) -> Vec<[Vec3; 3]> {
        let n = self.edge().len();
        let mut out = Vec::with_capacity(n * (self.rings.len() * 2 - 1));
        for k in 0..n {
            let j = (k + 1) % n;
            out.push([self.middle, self.rings[0][k], self.rings[0][j]]);
            out.extend(self.rings.windows(2).flat_map(|w| [[w[0][k], w[1][k], w[1][j]], [w[0][k], w[1][j], w[0][j]]]));
        }
        out
    }
}

/// The shape of a junction's pad: the polygon through the arms' mouths and the
/// corners' curb lines (`junction::pad_outline`), each point at the height of
/// the road beside it, over the node's own.
pub(super) fn pad_shape(cx: &StreetCtx, nid: NodeId, node: &nd_sim::roads::Node, arms: &[Mouth]) -> Option<Pad> {
    let i = nid.0;
    let node_corners = cx.corners.by_node.get(&i);
    let corner_of = |sa: SegmentId, sb: SegmentId| node_corners.into_iter().flatten().find(|c| c.arms[0].2 == sa && c.arms[1].2 == sb && !c.pad.is_empty());
    let mouth = |s: SegmentId| arms.iter().find(|m| m.seg == s).map_or(0.0, |m| m.at);
    let outline = junction::pad_outline_with(node.pos, arms, &|sa, sb| corner_of(sa, sb).map_or_else(Vec::new, |c| c.pad_between([sa, sb].map(mouth))));
    if outline.len() < 3 {
        return None;
    }
    let z0 = cx.node_z(nid);
    // How far the road stands over the node at `p`, between two arms (or beside
    // one, both the same).
    let rise = |two: [usize; 2], p: Vec2| match two.map(|k| cx.arm_run.get(&(i, arms[k].seg.0))) {
        [Some(&ra), Some(&rb)] if !cx.lifts.is_empty() => cx.between_arms(nid, [ra, rb], p) - z0,
        _ => 0.0,
    };
    let local = |pp: &junction::PadPoint| {
        let [a, b] = pp.arms.map(|k| arms[k].seg);
        match corner_of(a, b).filter(|_| a != b && !cx.lifts.is_empty()) {
            // The corner's own apron or its curb starts here: at its height.
            Some(c) => cx.corner_z(nid, c)(pp.p) - z0,
            None => rise(pp.arms, pp.p),
        }
    };
    const TOP: f32 = ASPHALT_Y + 0.01;
    let at = |pp: &junction::PadPoint| Vec3::new(pp.p.x, TOP + local(pp), pp.p.y);
    // What `p`, on the curb of arm `k`, is beside: that arm. But where one leaves
    // at a narrow angle the curb of the arm opposite it reaches past the node, and
    // lies along the street that runs straight on.
    let beside_at = |k: usize, p: Vec2| {
        let along = |m: &Mouth| (p - node.pos).dot(m.dir);
        let off = |k: usize| (p - node.pos).perp_dot(arms[k].dir).abs() - arms[k].hw;
        let on = || (0..arms.len()).filter(|&k| along(&arms[k]) > 0.0 && arms[k].ring.is_none()).min_by(|&a, &b| off(a).total_cmp(&off(b)));
        if along(&arms[k]) < 0.0 { on().unwrap_or(k) } else { k }
    };
    // The points of its edge, and the arms each is between.
    let mut ring: Vec<Vec3> = Vec::with_capacity(outline.len());
    let mut beside: Vec<[usize; 2]> = Vec::with_capacity(outline.len());
    for (p, q) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let (a, b) = (at(p), at(q));
        ring.push(a);
        beside.push(p.arms);
        // [r44-bends] From one arm to the next the pad's edge follows the two
        // on a slope: straight between the mouths of a ring's pieces on a
        // crest, the asphalt dipped more than a meter under the road there.
        let two = [p.arms[1], q.arms[0]];
        // (Not across a mouth, nor from point to point of one curb.)
        if cx.lifts.is_empty() || p.arms == q.arms {
            continue;
        }
        // (However large a junction is said to be, no more of them than this.)
        let n = (p.p.distance(q.p) / 1.5).ceil().min(200.0) as usize;
        let point = |k: usize| {
            let c = p.p.lerp(q.p, k as f32 / n as f32);
            junction::PadPoint { p: c, arms: if two[0] == two[1] { [beside_at(two[0], c); 2] } else { two } }
        };
        let between: Vec<junction::PadPoint> = (1..n).map(point).collect();
        if between.iter().enumerate().any(|(k, c)| (at(c).y - a.y - (b.y - a.y) * (k + 1) as f32 / n as f32).abs() > 0.03) {
            beside.extend(between.iter().map(|c| c.arms));
            ring.extend(between.iter().map(at));
        }
    }
    // [r46-tables] And between the middle and its edge: where two streets part
    // at a narrow angle the pad is 40 m long, level as far as the crosswalks and
    // falling away with its arms from there. (Straight from the middle to its
    // edge, the asphalt lay up to 1.3 m under the street people drive on.) In as
    // few steps as follow every arm to 3 cm.
    const FINE: usize = 24;
    let far = |k: usize| Vec2::new(ring[k].x, ring[k].z);
    let heights: Vec<[f32; FINE + 1]> = if ring.iter().all(|p| (p.y - TOP).abs() < 0.03) {
        Vec::new()
    } else {
        let along = |k: usize| {
            let off = ring[k].y - TOP - rise(beside[k], far(k));
            std::array::from_fn(|s| {
                let t = s as f32 / FINE as f32;
                TOP + rise(beside[k], node.pos.lerp(far(k), t)) + off * t
            })
        };
        (0..ring.len()).map(along).collect()
    };
    let follows = |steps: usize| {
        let len = FINE / steps;
        heights.iter().all(|h| h.chunks_exact(len).enumerate().all(|(j, part)| part.iter().enumerate().all(|(s, y)| (part[0] + (h[(j + 1) * len] - part[0]) * s as f32 / len as f32 - y).abs() < 0.03)))
    };
    let steps = [1, 2, 3, 4, 6, 8, 12].into_iter().find(|&n| follows(n)).unwrap_or(FINE);
    let mut rings: Vec<Vec<Vec3>> = (1..steps)
        .map(|j| {
            let p = |k: usize| node.pos.lerp(far(k), j as f32 / steps as f32);
            (0..ring.len()).map(|k| Vec3::new(p(k).x, heights[k][j * FINE / steps], p(k).y)).collect()
        })
        .collect();
    rings.push(ring);
    Some(Pad { middle: Vec3::new(node.pos.x, TOP, node.pos.y), rings })
}

/// A junction's pad (`pad_shape`; the node pass adds the node's height), worn
/// like the corners at a cheap junction.
pub(super) fn draw_pad(cx: &StreetCtx, g: &mut Geometry, nid: NodeId, node: &nd_sim::roads::Node, arms: &[Mouth]) {
    let i = nid.0;
    let Some(pad) = pad_shape(cx, nid, node, arms) else { return };
    let worn = cx.node_worn(i);
    let (v, ix) = (g.get(Asphalt).positions.len(), g.get(Asphalt).indices.len());
    let asphalt_c = cx.asphalt_node(i);
    g.part(Asphalt).ground_fan(pad.middle, &pad.rings[0], asphalt_c);
    for w in pad.rings.windows(2) {
        g.part(Asphalt).ground_band(&w[0], &w[1], asphalt_c);
    }
    // [r44-bends] Where the curbs of two arms meet at different heights the
    // asphalt steps between them, along the line from the node to that corner.
    // The fan has the upright piece face one way only: from the other side
    // one looked through it at the sky.
    for [a, b, c] in pad.faces() {
        let n = (b - a).cross(c - a);
        let step = a.y.max(b.y).max(c.y) - a.y.min(b.y).min(c.y);
        if step > 0.02 && n.y.abs() < 0.7 * n.length() {
            for side in [n, -n] {
                g.part(Asphalt).tri_facing(a, b, c, side, asphalt_c);
            }
        }
    }
    // [pt-visual] On a slope the pad's edge runs straight between a few
    // points while the corners' aprons beside it follow their arms' profiles,
    // so at a steep junction the two part by a vertical sliver and the
    // ground showed through. A skirt of asphalt hangs from the pad's edge
    // down past any such step (hidden on the flat, where there is none).
    if !cx.lifts.is_empty() {
        let ring = pad.edge();
        let n = ring.len();
        let c = Vec3::new(node.pos.x, 0.0, node.pos.y);
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let mid = (a + b) * 0.5 - c;
            let out = Vec3::new(mid.x, 0.0, mid.z).normalize_or_zero();
            let drop = 0.9;
            g.part(Asphalt).quad_facing([a - Vec3::Y * drop, b - Vec3::Y * drop, b, a], out, asphalt_c);
        }
    }
    if worn {
        weather_tail(g, vec![(Asphalt, v, ix)]);
    }
}

/// A junction's arms: the zebra where the walk graph's crosswalk is and a
/// stop line behind it, or on a roundabout the arm's splitter island and
/// give-way line.
pub(super) fn draw_arm_marks(cx: &StreetCtx, g: &mut Geometry, nid: NodeId, arms: &[Mouth]) {
    let z0 = cx.node_z(nid);
    for m in arms {
        let from = marks(g);
        arm_marks(cx, g, nid, m);
        // [r44-bends] On the arm as it climbs or falls from the node (the
        // node pass adds the node's own height): all at that height, a
        // crosswalk hung over a street that falls away from its junction and
        // lay buried in one that climbs.
        if let Some(&ri) = cx.arm_run.get(&(nid.0, m.seg.0)).filter(|&&ri| cx.climbs(ri)) {
            lift_since(g, &from, |p| cx.run_z(ri, p) - z0);
        }
    }
}

/// One arm's crosswalk and stop line, or its splitter island and give-way
/// line, as if it lay level with the node.
fn arm_marks(cx: &StreetCtx, g: &mut Geometry, nid: NodeId, m: &Mouth) {
    let (pal, roads) = (cx.pal, cx.roads);
    let i = nid.0 as usize;
    let on_ring = roads.ring_of_node(nid).is_some();
    let r = cx.net.node_radius.get(i).copied().unwrap_or(4.0) + 0.3;
    let sid = m.seg;
    let seg = roads.segment(sid);
    let hw = seg.half_width();
    // [r47-cross] Out along the street as it runs.
    let (line, place) = (nd_sim::walk::arm_line(roads, nid, sid), nd_sim::walk::crosswalk_place(roads, nid, sid));
    if on_ring {
        // No crossing on the ring itself; arms get theirs set back
        // past a splitter island, and a give-way line at the mouth.
        if roads.ring_of_segment(sid).is_none() {
            // [r1-roads] (K48) No zebra where the walk graph closed the
            // arm's crossing (a footbridge, a dead-end stub walked round).
            let mid = nd_sim::walk::crosswalk_setback(roads, nid, sid);
            let paint = !crosswalk_closed(cx.inp.closed, place.mid);
            roundabout_arm(g, pal, &line, r, mid, seg, seg.a.0 as usize == i, paint);
        }
        return;
    }
    // The zebra where the walk graph's crosswalk is (and the kerbs
    // drop): it used to be painted at the junction's radius whatever
    // the set-back, so at a sharp corner the paint and the curb cut
    // were metres apart and two arms' zebras overlapped.
    // [footbridge] None where a footbridge replaced the crosswalk:
    // the stop line moves up to the junction's mouth, or to where the lanes
    // end if they end before it.
    // [w1-roads] A lit off-ramp mouth is a marked crossing too.
    let marked = junction::has_crosswalk(roads, nid, sid) || junction::lit_ramp_mouth(roads, cx.net, nid, sid);
    let (at, d) = if marked && !crosswalk_closed(cx.inp.closed, place.mid) {
        let half = nd_sim::walk::CROSSWALK_HALF;
        zebra(g, pal, place.mid - place.away * half, place.mid + place.away * half, place.away.perp(), hw, |_| false);
        point_along(&line, nd_sim::walk::crosswalk_setback(roads, nid, sid) + half + 0.5)
    } else {
        point_along(&junction::arm_way(roads, nid, sid), m.stop)
    };
    let (incoming, outgoing) = if seg.a.0 as usize == i { (seg.lanes_bwd, seg.lanes_fwd) } else { (seg.lanes_fwd, seg.lanes_bwd) };
    // [r23-roads] (GAP-6) No line across a main road at a junction
    // without signals; a side road's give-way or stop line is drawn
    // with its sign (`road_signs`).
    let unsignalised = cx.net.node_intersection.get(i).and_then(|&k| cx.net.intersections.get(k)).is_some_and(|it| !it.signalized && it.approaches >= 3);
    let control = cx.controls.get(&(nid.0, sid.0)).copied();
    if unsignalised && control.is_some_and(|c| c != nd_sim::traffic::Control::Open) {
        return;
    }
    if incoming > 0 {
        let w = incoming as f32 * LANE_WIDTH;
        let right = d.perp();
        // [r47-cross] Across the lanes that come in. (On a one-way street they lie in the middle,
        // and half the line lay on the sidewalk.)
        let centre = at - right * (outgoing as f32 * LANE_WIDTH * 0.5);
        g.part(Paint).ground_strip(&[centre - right * w * 0.5, centre + right * w * 0.5], 0.4, MARK_Y + 0.002, rgba(mul(pal.lane_marker, 1.1)));
    }
}

/// Junction corners: a rounded kerb from one arm's pavement round to the
/// next, the paving behind it out to where the arms' pavements end, and
/// asphalt out to where the kerb lines would have met, so no bare ground
/// shows between the arms. The kerb drops where the arms' crosswalks cross
/// it. Each corner is set on the heights of the two runs it joins, blended
/// along it; a cheap junction's corners are worn like its streets.
pub(super) fn draw_corners(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    let (pal, roads) = (cx.pal, cx.roads);
    for (node, list) in it.corners.iter().filter(|_| cx.inp.layer.keeps(false)).map(|n| (*n, &cx.corners.by_node[n])) {
        let nid = NodeId(node);
        let centre = roads.node(nid).pos;
        let worn = worn_marks(g);
        for corner in list {
            let from = marks(g);
            let corner_cuts = cx.corner_cuts(corner);
            // [r25-walled] In the junction's street kit.
            let cols = cx.kerb_cols_kit(cx.node_kit(node));
            kerb_ribbon(g, &corner.kerb, Some(corner.ways()), -1.0, CORNER_RIBBON, false, corner.stub, &corner_cuts, &cols);
            if corner.apron.len() >= 3 {
                g.part(Asphalt).ground_polygon(&corner.apron, ASPHALT_Y + 0.01, cx.asphalt_node(node));
            }
            if corner.fill.len() >= 3 {
                corner_fill(g, corner, centre, cols.paving);
            }
            // Bollards on the corner of a junction proper, behind the kerb
            // where turning lorries cut it.
            if roads.street_degree(nid) >= 3 && corner.turn < -0.5 {
                let kerb = Polyline::new(&corner.kerb);
                let len = path_length(&corner.kerb);
                for ds in [-0.7f32, 0.7] {
                    let (p, d) = kerb.at(len * 0.5 + ds);
                    bollard_world(g, p + Vec2::new(d.y, -d.x) * 0.55, mul(pal.steel, 0.7));
                }
            }
            if !cx.lifts.is_empty() {
                // Between the two arms' profiles.
                lift_since(g, &from, cx.corner_z(nid, corner));
                close_apron(cx, g, nid, corner);
            }
        }
        if cx.node_worn(node) {
            weather_tail(g, worn);
        }
    }
}

/// [r44-bends] A corner's asphalt runs straight from its tip, where the curb
/// lines of its two arms meet, to the two ends of its curb: beside the pad's
/// edge as far as an arm's mouth, beside that arm's own asphalt from there on.
/// Where it lies higher or lower than they do (between two streets that climb
/// and fall apart) the step is closed, to be seen from both sides.
fn close_apron(cx: &StreetCtx, g: &mut Geometry, nid: NodeId, corner: &Corner) {
    if corner.turn >= 0.0 || corner.apron.len() < 3 {
        return;
    }
    let (z, here, color) = (cx.corner_z(nid, corner), cx.roads.node(nid).pos, cx.asphalt_node(nid.0));
    // Along each arm, piece by piece where it bends (`Parted`).
    let mut pieces: Vec<(usize, SegmentId, [(f32, Vec2); 2])> = Vec::new();
    for (k, (&(run, _, seg), end)) in corner.arms.iter().zip([corner.kerb[0], corner.kerb[corner.kerb.len() - 1]]).enumerate() {
        let Some(m) = cx.pad_mouths.get(&nid.0).and_then(|v| v.iter().find(|m| m.seg == seg)) else { continue };
        let line = match &corner.parted {
            Some(l) => {
                let far = l.edges[k].last().map_or(0.0, |e| e.0);
                std::iter::once((l.along[k], l.at)).chain(l.edge(k, l.along[k], far)).chain([(far, end)]).collect()
            }
            None => [corner.apron[0], end].map(|p| ((p - here).dot(m.dir), p)).to_vec(),
        };
        // (As far as the arm's mouth the pad has the same bends.)
        pieces.extend(line.windows(2).filter(|w| corner.parted.is_none() || w[1].0 > m.at).map(|w| (run, seg, [w[0], w[1]])));
    }
    for (run, seg, [(s_tip, tip), (s_end, end)]) in pieces {
        let Some(m) = cx.pad_mouths.get(&nid.0).and_then(|v| v.iter().find(|m| m.seg == seg)) else { continue };
        // (Past 1 where the curb ends before the mouth.)
        let mouth = ((m.at - s_tip) / (s_end - s_tip).max(0.01)).max(0.0);
        let [z_tip, z_end] = [tip, end].map(&z);
        let z_mouth = cx.run_z(run, tip.lerp(end, mouth));
        // The two edges at `t` of the way from tip to curb, the corner's first.
        let edges = |t: f32| {
            let p = tip.lerp(end, t);
            let beside = if t < mouth { z_tip + (z_mouth - z_tip) * t / mouth } else { cx.run_z(run, p) };
            [z_tip + (z_end - z_tip) * t, beside].map(|y| Vec3::new(p.x, ASPHALT_Y + 0.01 + y, p.y))
        };
        let from = mouth.min(1.0);
        let at = std::iter::once(0.0).chain((0..=4).map(|k| from + (1.0 - from) * k as f32 * 0.25).filter(|t| *t > 0.001)).collect::<Vec<f32>>();
        for w in at.windows(2) {
            let ([a, a1], [b, b1]) = (edges(w[0]), edges(w[1]));
            if (a.y - a1.y).abs().max((b.y - b1.y).abs()) > 0.01 {
                // A little into the lower one (an arm's asphalt lies 1 cm
                // under the pad's).
                let into = Vec3::Y * 0.03;
                let [a, a1] = if a.y < a1.y { [a - into, a1] } else { [a, a1 - into] };
                let [b, b1] = if b.y < b1.y { [b - into, b1] } else { [b, b1 - into] };
                let across = Vec3::new(-m.dir.y, 0.0, m.dir.x);
                for side in [across, -across] {
                    g.part(Asphalt).quad_facing([a, b, b1, a1], side, color);
                }
            }
        }
    }
}

/// The paving filling a junction corner behind its kerb ribbon, and its
/// edges down to the ground.
pub(super) fn corner_fill(g: &mut Geometry, corner: &Corner, center: Vec2, paving_c: [f32; 4]) {
    // 3 mm over the pavements it overlaps (theirs at KERB_H -
    // 0.01, with other UVs): one surface wins, no flicker.
    corner.fill_parts().iter().for_each(|part| g.part(Paving).ground_polygon(part, CORNER_FILL_Y, paving_c));
    let mut edges: Vec<(Vec2, Vec2, Option<Vec2>)> = corner.rim.windows(2).map(|w| (w[0], w[1], None)).collect();
    if corner.stub && !corner.rim.is_empty() {
        // Where the paving stops beside a link with none: its
        // two ends (one of them hidden under the other arm's).
        let (k0, k1) = (corner.kerb[0], corner.kerb[corner.kerb.len() - 1]);
        let back_last = corner.fill[corner.fill.len() - corner.rim.len() - 1];
        edges.push((back_last, corner.rim[0], Some(k1 - corner.kerb[corner.kerb.len() - 2])));
        edges.push((corner.rim[corner.rim.len() - 1], corner.fill[0], Some(k0 - corner.kerb[1])));
    }
    for (p, q, facing) in edges {
        let n = Vec2::new(-(q - p).y, (q - p).x);
        let toward = facing.unwrap_or((p + q) * 0.5 - center);
        let n = if n.dot(toward) < 0.0 { -n } else { n };
        let y = CORNER_FILL_Y;
        g.part(Paving).quad_facing([Vec3::new(p.x, 0.0, p.y), Vec3::new(q.x, 0.0, q.y), Vec3::new(q.x, y, q.y), Vec3::new(p.x, y, p.y)], Vec3::new(n.x, 0.0, n.y), paving_c);
    }
}

/// [pedestrians] Mid-block zebras on long blocks, with a beacon post at
/// each kerb.
pub(super) fn draw_midblock(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    let (pal, roads) = (cx.pal, cx.roads);
    for (sid, t) in it.midblock.iter().map(|&i| cx.inp.midblock[i]) {
        let seg = roads.segment(sid);
        // Each layer draws only its own roads' crossings: these used to be
        // drawn in every layer, so the underground view showed zebras and
        // beacons floating over the surface streets.
        if !cx.inp.layer.keeps(seg.tunnel) {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let d = (b - a).normalize_or_zero();
        let right = Vec2::new(-d.y, d.x);
        let hw = seg.half_width();
        let at = a.lerp(b, t);
        if crosswalk_closed(cx.inp.closed, at) {
            continue;
        }
        // [elevation] At the road's own height along the segment.
        let z = nd_sim::landscape::way_height(roads, cx.heights, cx.inp.inner, sid, t);
        at_height(g, z, |g| {
            zebra(g, pal, at - d * nd_sim::walk::CROSSWALK_HALF, at + d * nd_sim::walk::CROSSWALK_HALF, right, hw, |_| false);
            for side in [-1.0f32, 1.0] {
                let p = at + right * side * (hw + 0.45) + d * (nd_sim::walk::CROSSWALK_HALF + 0.3);
                g.part(Matte).cylinder(p, 0.06, 0.05, 0.0, 2.6, 6, rgba(CHARCOAL));
                g.part(Glow).boxed(Vec3::new(p.x, 2.75, p.y), Vec3::splat(0.3), 0.0, rgba(pal.beacon));
            }
        });
    }
}

/// [pedestrians] Walk / don't walk heads on signalised crosswalks: a short
/// pole at each kerb with a head facing across.
pub(super) fn draw_ped_signals(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    let (roads, net) = (cx.roads, cx.net);
    for post in it.peds.iter().filter(|p| !crosswalk_closed(cx.inp.closed, p.crosswalk)) {
        // The junction the crosswalk belongs to decides the layer and the
        // height (not the nearest node, which may be another road's).
        let Some(node) = net.intersections.get(post.inter).map(|i| i.node) else { continue };
        if !cx.inp.layer.keeps(tunnel_node(roads, node)) {
            continue;
        }
        at_height(g, cx.node_z(node), |g| {
            g.part(Matte).cylinder(post.pole, 0.07, 0.06, 0.0, PED_HEAD_Y + 0.4, 6, rgba(CHARCOAL));
            let f = Vec2::from_angle(post.heading);
            let head = Vec3::new(post.pole.x + f.x * 0.12, PED_HEAD_Y, post.pole.y + f.y * 0.12);
            g.part(Matte).boxed(head, Vec3::new(0.34, 0.62, 0.34), 0.0, rgba(DARK));
        });
    }
}

/// Signal posts: pole at the kerb, arm over the approach, one head per lane.
pub(super) fn draw_signals(cx: &StreetCtx, it: &CellItems, g: &mut Geometry) {
    let roads = cx.roads;
    let heights = cx.heights;
    for post in &it.signals {
        // Layer and height from the junction the approach feeds: two
        // nearest-node scans per post were O(nodes) each, and a node with
        // no live roads counted as underground (`all` of nothing).
        if !cx.inp.layer.keeps(roads.nodes.get(post.node.0 as usize).is_some_and(|_| tunnel_node(roads, post.node))) {
            continue;
        }
        // [interchange] The arm keeps its clearance over the lanes it hangs
        // over: on an approach climbing to the junction from below (or
        // falling to it) the road under the heads stands higher than the
        // junction the post is set on, and the arm hung 3.2 m over it.
        let z = cx.node_z(post.node);
        let rise = if heights.is_empty() {
            0.0
        } else {
            let (sa, sb) = roads.segment_points(post.seg);
            let len = sa.distance(sb).max(1e-3);
            post.heads
                .iter()
                .chain(std::iter::once(&post.leftmost))
                .map(|&h| {
                    let t = nd_sim::roads::project_on_segment(h, sa, sb).0;
                    nd_sim::landscape::way_height(roads, heights, cx.inp.inner, post.seg, t) - z
                })
                .fold(0.0f32, f32::max)
                .min(len)
        };
        at_height(g, z, |g| {
            let base = post.pole;
            let pole_h = super::signals::SIGNAL_POLE_H + rise;
            g.part(Matte).cylinder(base, 0.16, 0.12, 0.0, pole_h, 8, rgba(CHARCOAL));
            let a = Vec3::new(base.x, pole_h - 0.2, base.y);
            let b = Vec3::new(post.leftmost.x, pole_h - 0.2, post.leftmost.y);
            g.part(Matte).beam(a, b, 0.18, rgba(CHARCOAL));
            for lamp in &post.heads {
                let head = Vec3::new(lamp.x, super::signals::SIGNAL_HEAD_Y + rise, lamp.y);
                g.part(Matte).boxed(head, Vec3::new(0.35, 1.1, 0.4), -post.heading, rgba(DARK));
                g.part(Matte).beam(Vec3::new(lamp.x, pole_h - 0.2, lamp.y), head + Vec3::Y * 0.55, 0.08, rgba(CHARCOAL));
            }
        });
    }
}

/// Where an arm meets a roundabout: a splitter island down the middle of a
/// two-way arm, a zebra set back from the ring across it (with a refuge in
/// the island) with its middle `mid` out from the node, where the walk
/// graph's crossing is (`nd_sim::walk::crosswalk_setback`), and a dashed
/// give-way line across the lanes going in.
#[allow(clippy::too_many_arguments)]
pub(super) fn roundabout_arm(g: &mut Geometry, pal: &Palette, arm: &[Vec2], r: f32, mid: f32, seg: &nd_sim::Segment, from_a: bool, with_zebra: bool) {
    let hw = seg.half_width();
    let (outgoing, incoming) = if from_a { (seg.lanes_fwd, seg.lanes_bwd) } else { (seg.lanes_bwd, seg.lanes_fwd) };
    let total = (outgoing + incoming) as f32;
    // The boundary between the directions, as a lateral offset (right of
    // the way out positive): lanes going out keep right, lanes coming in are left.
    let divide = (incoming as f32 - total * 0.5) * LANE_WIDTH;
    // [r17-roundabouts] Set back two car lengths (it was at r + 5 to
    // r + 7.4, one short car out); the island runs on past it.
    let half = nd_sim::walk::CROSSWALK_HALF;
    let (z0, z1) = ((mid - half).max(r + 2.0), (mid + half).max(r + 4.4));
    if outgoing > 0 && incoming > 0 {
        for (s0, s1, w0) in [(r + 0.9, z0 - 0.3, 0.5), (z1 + 0.3, z1 + 4.6, 0.9)] {
            let along = |from: f32, to: f32| offset_path(&part(arm, from, to), divide);
            g.part(Concrete).path_box(&along(s0, s1), 0.0, w0, 0.0, KERB_H, rgba(pal.curb));
            g.part(Paint).path_strip(&along(s0 - 0.6, s1 + 0.6), 0.0, w0 + 0.5, MARK_Y, rgba(mul(pal.lane_marker, 0.5)));
        }
    }
    if with_zebra {
        let (at, d) = point_along(arm, (z0 + z1) * 0.5);
        let half = d * (z1 - z0) * 0.5;
        zebra(g, pal, at - half, at + half, d.perp(), hw, |s| !((s - divide).abs() > 0.6 || outgoing == 0 || incoming == 0));
    }
    if incoming > 0 {
        let (l0, l1) = (-(hw - SHOULDER), divide);
        let (at, d) = point_along(arm, r + 0.9);
        let mut x = l0 + 0.3;
        while x + 0.6 < l1 {
            let p = at + d.perp() * x;
            g.part(Paint).ground_strip(&[p, p + d.perp() * 0.6], 0.35, MARK_Y + 0.003, rgba(mul(pal.lane_marker, 1.1)));
            x += 1.1;
        }
    }
}

/// Neglect on a cheap street: potholes as dark patches on the carriageway,
/// cracks across the pavement slabs and litter blown up against the kerb.
/// The strips themselves are untouched; this only lays thin things on top.
pub(super) fn street_grit(g: &mut Geometry, pal: &Palette, walk: &[Vec2], hw: f32, len: f32, rng: &mut impl Rng) {
    let pothole = rgba(mul(pal.asphalt, 0.5));
    let crack = rgba(mul(pal.paving, 0.35));
    let walk_line = Polyline::new(walk);
    let at = |s: f32| {
        let (p, d) = walk_line.at(s);
        (p, d, Vec2::new(-d.y, d.x))
    };
    // Potholes.
    let lane_room = hw - SHOULDER - 0.7;
    if lane_room > 0.2 {
        let mut s = rng.random_range(3.0..12.0);
        while s < len - 2.0 {
            let (p, _, right) = at(s);
            let c = p + right * rng.random_range(-lane_room..lane_room);
            let r = rng.random_range(0.3..0.8);
            let rot = rng.random_range(0.0..std::f32::consts::TAU);
            let squash = rng.random_range(0.6..1.0);
            let poly: Vec<Vec2> = (0..7)
                .map(|k| {
                    let a = k as f32 / 7.0 * std::f32::consts::TAU;
                    let (x, y) = (a.cos() * r, a.sin() * r * squash);
                    c + Vec2::new(x * rot.cos() - y * rot.sin(), x * rot.sin() + y * rot.cos())
                })
                .collect();
            g.part(Asphalt).ground_polygon(&poly, ASPHALT_Y + 0.006, pothole);
            s += rng.random_range(9.0..22.0);
        }
    }
    // Cracks in the pavement slabs, with a branch now and then.
    let mut s = 2.0;
    while s < len - 1.0 {
        for side in [-1.0f32, 1.0] {
            if !rng.random_bool(0.55) {
                continue;
            }
            let (p, d, right) = at(s);
            let yaw = d.y.atan2(d.x) + rng.random_range(-0.6..0.6);
            let c = p + right * side * (hw + 0.3 + rng.random_range(0.4..SIDEWALK - 0.8));
            let l = rng.random_range(0.6..2.2);
            g.part(Matte).boxed(Vec3::new(c.x, KERB_H - 0.005, c.y), Vec3::new(l, 0.012, 0.05), yaw, crack);
            if rng.random_bool(0.5) {
                let b = c + Vec2::new(yaw.cos(), yaw.sin()) * l * 0.3;
                g.part(Matte).boxed(Vec3::new(b.x, KERB_H - 0.005, b.y), Vec3::new(l * 0.5, 0.012, 0.05), yaw + rng.random_range(0.6..1.2), crack);
            }
        }
        s += rng.random_range(4.0..9.0);
    }
    // Litter against the kerb: bags, cans, sheets of plastic, cardboard.
    let mut s = 1.0;
    while s < len - 1.0 {
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let (p, d, right) = at(s);
        let c = p + right * side * (hw + rng.random_range(0.35..1.1));
        let yaw = d.y.atan2(d.x) + rng.random_range(0.0..std::f32::consts::TAU);
        let base = KERB_H - 0.01;
        match rng.random_range(0..4) {
            0 => g.part(Tarp).boxed(Vec3::new(c.x, base + 0.14, c.y), Vec3::new(0.4, 0.28, 0.32), yaw, rgba(pal.litter_bag)),
            1 => g.part(Matte).boxed(Vec3::new(c.x, base + 0.06, c.y), Vec3::new(0.1, 0.12, 0.1), yaw, rgba(mul(pal.paving, 1.4))),
            2 => g.part(Tarp).boxed(Vec3::new(c.x, base + 0.01, c.y), Vec3::new(0.5, 0.02, 0.4), yaw, rgba(mul(pick(rng, &pal.tarp_colors), 0.8))),
            _ => g.part(Wood).boxed(Vec3::new(c.x, base + 0.025, c.y), Vec3::new(0.6, 0.05, 0.45), yaw, rgba(mul(pal.plywood, 0.75))),
        }
        s += rng.random_range(5.0..14.0);
    }
}
