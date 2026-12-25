//! Kerbs, junction corners and curb cuts.

use super::*;

// ── kerbs, corners and curb cuts ────────────────────────────────────────────

/// Curb width (its road-side face is at the carriageway's half width), and
/// where a crosswalk meets it the flare either side, the landing behind it
/// (the tactile pad lies there) and the ramp back up to the sidewalk.
/// [r45-crowd] The sim's own, for the feet of those who stand there
/// (`nd_sim::walk::curb_cut`).
pub(super) use nd_sim::walk::{CURB_DROP as KERB_DROP, CURB_WIDTH as KERB_W, CUT_FLARE, CUT_LANDING, CUT_RAMP};
/// Depth of a tactile pad (the real ones are 0.8 m deep at a crossing).
pub(super) const TACTILE_DEPTH: f32 = 0.8;
/// How deep a corner's kerb ribbon reaches into the pavement: to the top of
/// a curb cut's ramp. The flat paving fill of the corner begins there.
pub(super) const CORNER_RIBBON: f32 = KERB_W + CUT_LANDING + CUT_RAMP;
/// The lines the ribbon runs along, that deep into the pavement: the curb's
/// face and back, the end of a curb cut's landing and the top of its ramp.
pub(super) const RIBBON: [f32; 4] = [0.0, KERB_W, KERB_W + CUT_LANDING, CORNER_RIBBON];
/// The paving that fills a junction corner behind its kerb ribbon: a layer
/// over the arms' pavements (KERB_H - 0.01) where it overlaps them.
pub(super) const CORNER_FILL_Y: f32 = KERB_H - 0.007;

/// Where a crosswalk meets the kerbs of the street it crosses: a band
/// `half` either side of `mid` along the street, as far out to either side
/// as the street's pavements reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cut {
    /// On the street's centre line, in the middle of the crosswalk.
    pub mid: Vec2,
    /// Along the street.
    pub along: Vec2,
    pub half: f32,
    /// How far across the street (from its centre line) the cut applies.
    pub reach: f32,
}

impl Cut {
    pub(super) fn u(&self, p: Vec2) -> f32 {
        (p - self.mid).dot(self.along)
    }

    pub(super) fn near(&self, p: Vec2) -> bool {
        (p - self.mid).perp_dot(self.along).abs() <= self.reach
    }

    /// How far the kerb at `p` is dropped: 1 across the crosswalk, falling
    /// to 0 over the flares.
    pub(super) fn drop(&self, p: Vec2) -> f32 {
        if !self.near(p) {
            return 0.0;
        }
        let u = self.u(p).abs();
        if u <= self.half {
            1.0
        } else {
            (1.0 - (u - self.half) / CUT_FLARE).max(0.0)
        }
    }

    pub(super) fn on_pad(&self, p: Vec2) -> bool {
        self.near(p) && self.u(p).abs() <= self.half + 1e-3
    }
}

/// The segment joining two nodes, if one is alive.
pub(super) fn segment_between(roads: &RoadNetwork, na: NodeId, nb: NodeId) -> Option<SegmentId> {
    roads.node(na).segments.iter().copied().find(|&s| {
        let sg = roads.segment(s);
        sg.alive && ((sg.a == na && sg.b == nb) || (sg.a == nb && sg.b == na))
    })
}

/// Every place a marked crosswalk meets the kerbs, by the segment crossed:
/// a junction's crosswalk across each arm (where `nd_sim::walk` puts it and
/// the paint goes), mid-block zebras, and the zebra where a footpath
/// crosses a street. The kerbs drop wherever these meet them.
pub(crate) fn crossing_cuts(roads: &RoadNetwork, midblock: &[(SegmentId, f32)]) -> HashMap<u32, Vec<Cut>> {
    let mut out: HashMap<u32, Vec<Cut>> = HashMap::new();
    let mut add = |sid: SegmentId, mid: Vec2, along: Vec2, half: f32| {
        let reach = roads.segment(sid).half_width() + SIDEWALK + 0.5;
        out.entry(sid.0).or_default().push(Cut { mid, along, half, reach });
    };
    for (i, node) in roads.nodes.iter().enumerate() {
        let nid = NodeId(i as u32);
        let streets: Vec<SegmentId> = node.segments.iter().copied().filter(|&s| roads.segment(s).alive && roads.segment(s).is_street()).collect();
        if streets.is_empty() || node.segments.iter().any(|&s| roads.segment(s).alive && roads.segment(s).is_rail()) {
            continue;
        }
        if streets.len() == 2 {
            // A footpath over a street: the zebra across it at the node.
            if node.segments.iter().any(|&s| roads.segment(s).alive && roads.segment(s).kind == RoadKind::Path) {
                let (a, b) = roads.segment_points(streets[0]);
                let d = (b - a).normalize_or_zero();
                for &s in &streets {
                    add(s, node.pos, d, 1.3);
                }
            }
            continue;
        }
        if streets.len() < 3 {
            continue;
        }
        // Nobody crosses a ring's own lanes on a marked crosswalk, nor a
        // highway or a tunnel (`nd_sim::walk::WalkGraph::junction`).
        let on_ring = roads.ring_of_node(nid).is_some();
        for &sid in &streets {
            let seg = roads.segment(sid);
            if seg.fronts_nothing() || (on_ring && roads.ring_of_segment(sid).is_some()) {
                continue;
            }
            let (a, b) = roads.segment_points(sid);
            let away = (if seg.a == nid { b - a } else { a - b }).normalize_or_zero();
            add(sid, node.pos + away * nd_sim::walk::crosswalk_setback(roads, nid, sid), away, nd_sim::walk::CROSSWALK_HALF);
        }
    }
    for &(sid, t) in midblock {
        let (a, b) = roads.segment_points(sid);
        add(sid, a.lerp(b, t), (b - a).normalize_or_zero(), nd_sim::walk::CROSSWALK_HALF);
    }
    out
}

/// The curb `face` (and its `normals`, the ways into the pavement), with a
/// point wherever the drop or the flare of one of the `cuts` begins or ends.
pub(super) fn cut_points(face: &[Vec2], normals: Option<&[Vec2]>, cuts: &[Cut]) -> (Vec<Vec2>, Vec<Vec2>) {
    let mut pts: Vec<Vec2> = vec![face[0]];
    let mut nrm: Vec<Vec2> = normals.map(|n| vec![n[0]]).unwrap_or_default();
    for (wi, w) in face.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let (na, nb) = normals.map_or((Vec2::ZERO, Vec2::ZERO), |n| (n[wi], n[wi + 1]));
        let mut ts: Vec<f32> = Vec::new();
        for k in cuts {
            if !(k.near(a) || k.near(b)) {
                continue;
            }
            let (ua, ub) = (k.u(a), k.u(b));
            if (ub - ua).abs() < 1e-5 {
                continue;
            }
            for thr in [-k.half - CUT_FLARE, -k.half, k.half, k.half + CUT_FLARE] {
                let t = (thr - ua) / (ub - ua);
                if t > 1e-3 && t < 1.0 - 1e-3 {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f32::total_cmp);
        let mut last = 0.0;
        for t in ts {
            if t - last > 1e-3 {
                pts.push(a.lerp(b, t));
                if normals.is_some() {
                    nrm.push(na.lerp(nb, t));
                }
                last = t;
            }
        }
        if b.distance(*pts.last().unwrap()) > 1e-3 {
            pts.push(b);
            if normals.is_some() {
                nrm.push(nb);
            }
        }
    }
    (pts, nrm)
}

/// The ways into the sidewalk from the points of a curb, and how far they go.
#[derive(Clone, Copy)]
pub(super) struct Ways<'a> {
    /// At each point, a meter of the way.
    pub(super) normals: &'a [Vec2],
    /// Behind the tip of a sharp fork, where the ways from both sides end.
    pub(super) split: Option<Split>,
}

/// [r45-crew] The line behind the tip of a sharp fork on which the sidewalks of
/// its two streets meet.
#[derive(Clone, Copy)]
pub(crate) struct Split {
    /// Where the two curb lines meet, and the way into the block from there.
    pub tip: Vec2,
    pub on: Vec2,
    /// How far behind the curb the tip's round has its center, on the line.
    pub round: f32,
}

impl<'a> Ways<'a> {
    pub(super) fn of(normals: &'a [Vec2]) -> Self {
        Ways { normals, split: None }
    }

    /// `off` into the sidewalk from `p`, its way being `n`, or as far as the line.
    pub(super) fn reach(&self, p: Vec2, n: Vec2, off: f32) -> Vec2 {
        let line = self.split.map(|s| {
            let across = n.perp_dot(s.on);
            // (Straight along it from the middle of the round.)
            if across.abs() < 1e-3 { s.round } else { (s.tip - p).perp_dot(s.on) / across }
        });
        p + n * line.filter(|t| *t > 0.0 && *t < off).unwrap_or(off)
    }
}

/// The colours a kerb ribbon is drawn in.
#[derive(Clone, Copy)]
pub(super) struct KerbColours {
    pub(super) kerb: [f32; 4],
    pub(super) paving: [f32; 4],
    pub(super) tactile: [f32; 4],
    /// [r12-grime] The street's wear (`weathering::street_grime`): when
    /// above zero the pavement is marked with its distance from the back
    /// edge, for the weeds and patches the shader draws there.
    pub(super) grime: f32,
}

/// [r12-grime] Mark the pavement vertices from `start` on with their
/// distance in from the back edge (`back` metres across, at station
/// `far`), taken from the nearest of the quad's corners and the station
/// each stands at, and the paving's span (`weathering::edge_aux`).
fn mark_pavement(m: &mut crate::mesh::MeshData, start: usize, corners: &[(Vec3, f32)], far: f32, span: f32, wear: f32) {
    if wear <= 0.0 {
        return;
    }
    m.set_aux_with(start, |p| {
        // Across the ground only: a dropped kerb's landing sits lower.
        let p = Vec2::new(p[0], p[2]);
        let flat = |c: Vec3| Vec2::new(c.x, c.z).distance_squared(p);
        let st = corners.iter().min_by(|a, b| flat(a.0).total_cmp(&flat(b.0))).map_or(far, |c| c.1);
        crate::weathering::edge_aux(wear, crate::weathering::pack_edge(far - st, span))
    });
}

/// A kerb and the pavement behind it along `face` (the kerb's road-side
/// edge), with the pavement on the `out` side (+1 right of travel, as
/// `offset_path` counts it) and `width` deep from the face. `back` closes
/// the sidewalk's far edge and `caps` its two ends. `ways`, if given,
/// are the exact ways into the sidewalk at each point of `face` (a rounded
/// corner's, whose mitred offsets fold over on its short chords, and a run's:
/// `StreetCtx::curb`).
///
/// Wherever a crosswalk in `cuts` meets it, the kerb drops to just above
/// the road across the crosswalk's width with a sloped flare either side;
/// behind it the pavement dips to a landing and ramps back up, and a
/// tactile pad lies on the landing. Heights are linear in position along
/// each straight piece of the kerb, so a point wherever a cut's band or
/// flare begins or ends is all the shape needs: a plain stretch is four
/// quads a piece, a curb cut a few dozen triangles more.
#[allow(clippy::too_many_arguments)]
pub(super) fn kerb_ribbon(g: &mut Geometry, face: &[Vec2], ways: Option<Ways>, out: f32, width: f32, back: bool, caps: bool, cuts: &[Cut], c: &KerbColours) {
    if face.len() < 2 || ways.is_some_and(|w| w.normals.len() != face.len()) {
        return;
    }
    let (pts, nrm) = cut_points(face, ways.map(|w| w.normals), cuts);
    let n = pts.len();
    if n < 2 {
        return;
    }
    let f: Vec<f32> = pts.iter().map(|&p| cuts.iter().map(|k| k.drop(p)).fold(0.0, f32::max)).collect();
    let pad: Vec<Option<usize>> = pts.iter().map(|&p| cuts.iter().position(|k| k.on_pad(p))).collect();
    // Stations across: the ribbon's, and the pavement's far edge (when it
    // reaches past the ramp).
    let mut st = RIBBON.to_vec();
    if width > CORNER_RIBBON + 0.01 {
        st.push(width);
    }
    let off = |o: f32| match ways {
        Some(w) => pts.iter().zip(&nrm).map(|(p, n)| w.reach(*p, *n, o)).collect(),
        None => offset_path(&pts, out * o),
    };
    let lines: Vec<Vec<Vec2>> = st.iter().map(|&o| off(o)).collect();
    let far = lines.len() - 1;
    let pad_lines = [off(KERB_W + 0.03), off(KERB_W + 0.03 + TACTILE_DEPTH)];
    let (top, c_paving) = (KERB_H - 0.01, c.paving);
    let kerb_y = |i: usize| KERB_H - KERB_DROP * f[i];
    let low_y = |i: usize| top - KERB_DROP * f[i];
    let v3 = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    // [r45-crew] On the inside of a tight bend a piece's far line may run the
    // other way: it is paved to where its two ends cross, what lies beyond is
    // its neighbors'. (A quad folded over itself is not drawn: a square of lawn
    // lay in the sidewalk.)
    let paved = |m: &mut crate::mesh::MeshData, q: [Vec3; 4]| {
        let [a, b, c, d] = q.map(|p| Vec2::new(p.x, p.z));
        let (u, v, w) = (d - a, c - b, b - a);
        let den = u.perp_dot(v);
        if w.dot(c - d) >= 0.0 || den.abs() < 1e-6 {
            m.quad_facing(q, Vec3::Y, c_paving);
        } else {
            m.tri_facing(q[0], q[1], q[0].lerp(q[3], (w.perp_dot(v) / den).clamp(0.0, 1.0)), Vec3::Y, c_paving);
        }
    };
    for i in 0..n - 1 {
        let j = i + 1;
        let d = (pts[j] - pts[i]).normalize_or_zero();
        if d == Vec2::ZERO {
            continue;
        }
        let inward = Vec2::new(-d.y, d.x) * out;
        let inward3 = Vec3::new(inward.x, 0.0, inward.y);
        let (l0, l1) = (&lines[0], &lines[1]);
        g.part(Concrete).quad_facing([v3(l0[i], kerb_y(i)), v3(l0[j], kerb_y(j)), v3(l1[j], kerb_y(j)), v3(l1[i], kerb_y(i))], Vec3::Y, c.kerb);
        g.part(Concrete).quad_facing([v3(l0[i], 0.0), v3(l0[j], 0.0), v3(l0[j], kerb_y(j)), v3(l0[i], kerb_y(i))], -inward3, c.kerb);
        let pave_from = g.get(Paving).positions.len();
        if f[i] == 0.0 && f[j] == 0.0 {
            let lf = &lines[far];
            paved(g.part(Paving), [v3(l1[i], top), v3(l1[j], top), v3(lf[j], top), v3(lf[i], top)]);
        } else {
            let (l2, l3) = (&lines[2], &lines[3]);
            paved(g.part(Paving), [v3(l1[i], low_y(i)), v3(l1[j], low_y(j)), v3(l2[j], low_y(j)), v3(l2[i], low_y(i))]);
            paved(g.part(Paving), [v3(l2[i], low_y(i)), v3(l2[j], low_y(j)), v3(l3[j], top), v3(l3[i], top)]);
            if far > 3 {
                let lf = &lines[far];
                paved(g.part(Paving), [v3(l3[i], top), v3(l3[j], top), v3(lf[j], top), v3(lf[i], top)]);
            }
        }
        // [r12-grime] Each corner of this piece at its station across.
        let corners: Vec<(Vec3, f32)> = (1..lines.len()).flat_map(|k| [(v3(lines[k][i], top), st[k]), (v3(lines[k][j], top), st[k])]).collect();
        mark_pavement(g.part(Paving), pave_from, &corners, st[far], st[far] - KERB_W, c.grime);
        if pad[i].is_some() && pad[i] == pad[j] {
            let y = top - KERB_DROP + 0.006;
            let (a, b) = (&pad_lines[0], &pad_lines[1]);
            g.part(Tactile).quad_facing([v3(a[i], y), v3(a[j], y), v3(b[j], y), v3(b[i], y)], Vec3::Y, c.tactile);
        }
        if back {
            let lf = &lines[far];
            g.part(Paving).quad_facing([v3(lf[i], 0.0), v3(lf[j], 0.0), v3(lf[j], top), v3(lf[i], top)], inward3, c.paving);
        }
    }
    if caps {
        for (i, k) in [(0, 1), (n - 1, n - 2)] {
            let away = (pts[i] - pts[k]).normalize_or_zero();
            let (a, b) = (lines[0][i], lines[far][i]);
            g.part(Paving).quad_facing([v3(a, 0.0), v3(b, 0.0), v3(b, top), v3(a, kerb_y(i))], Vec3::new(away.x, 0.0, away.y), c.paving);
        }
    }
}

/// One road arriving at a node where its run ends: where its kerbs and
/// pavements begin, and which sides have them.
pub(super) struct ArmEnd {
    pub(super) run: usize,
    /// The run starts at the node (else it ends there).
    pub(super) start: bool,
    /// The segment at the node.
    pub(super) seg: SegmentId,
    /// The run's points from the node outward.
    pub(super) path: Vec<Vec2>,
    pub(super) hw: f32,
    /// Pavement on the counter-clockwise side of the way out (toward the
    /// next arm round), and on the clockwise side.
    pub(super) pave_ccw: bool,
    pub(super) pave_cw: bool,
    /// A link with no sidewalks of its own (`Segment::ramp`, or [r45-crew] any
    /// road for cars only but a highway): a neighbor's kerb rounds the corner
    /// onto it and stops.
    pub(super) stub: bool,
    /// The middle of the traffic circle it is a piece of.
    pub(super) around: Option<Vec2>,
    pub(super) ang: f32,
}

/// The kerb round one corner of a junction, from one arm's pavement to the
/// next arm's counter-clockwise.
pub(crate) struct Corner {
    /// The kerb face, with the road on its left: from the first arm's kerb
    /// in toward the junction, round, and out along the second arm's.
    pub kerb: Vec<Vec2>,
    /// At each point of the kerb, the direction into the pavement.
    pub normals: Vec<Vec2>,
    /// Asphalt between a rounded curb and where the curb lines would meet, or
    /// where the two arms' lanes part (`parted`).
    pub apron: Vec<Vec2>,
    /// What a junction's pad reaches out to between the two arms: the tip where
    /// their curb lines meet (the apron goes on from there), the two corners of
    /// a street that goes on wider or narrower (`widening`), or the whole curb
    /// around the outside of a fork. [r45-pads] There the pad ran straight from
    /// arm to arm and the curb bows out past that: bare ground lay between them,
    /// and at a raised fork the sky showed.
    pub pad: Vec<Vec2>,
    /// Flat paving behind the kerb's ribbon, out to the arms' back edges.
    pub fill: Vec<Vec2>,
    /// The fill's far edge, closed with a side face.
    pub rim: Vec<Vec2>,
    /// The two arms: (run, starts here, segment).
    pub arms: [(usize, bool, SegmentId); 2],
    /// Signed turn of the kerb at the corner: negative for an ordinary
    /// corner rounded off, positive for one that wraps round the junction.
    pub turn: f32,
    /// One arm has no pavement: the kerb rounds onto it and ends there.
    pub stub: bool,
    /// [r45-crew] A corner rounded tighter than its curb's ribbon is deep (a sharp
    /// fork, a short street): where the ribbons of the two arms meet. They ran on
    /// through one another, the round's part of them folded over itself and was
    /// not drawn, and bare ground showed behind the tip of every sharp fork.
    pub split: Option<Split>,
    /// [r45-crew] Where an arm bends before its curb begins: how the two arms'
    /// lanes part.
    pub parted: Option<Parted>,
}

/// [r45-crew] The edges of two arms' lanes at a corner, each point with how far
/// along its arm it lies, and the spot where they part for good.
pub(crate) struct Parted {
    pub at: Vec2,
    /// How far along each arm that is.
    pub along: [f32; 2],
    pub edges: [Vec<(f32, Vec2)>; 2],
}

impl Parted {
    /// Of arms `a` and `b`, whose curbs begin `ends` along them. None where
    /// their edges do not cross, or do so just where the curb lines do (`tip`).
    fn of(a: &ArmEnd, b: &ArmEnd, ends: [f32; 2], tip: Vec2) -> Option<Self> {
        let edges = [(a, ends[0], a.hw), (b, ends[1], -b.hw)].map(|(m, end, off)| {
            let line = part(&m.path, 0.0, end);
            let mut s = 0.0;
            let along: Vec<f32> = (0..line.len()).map(|k| { s += if k > 0 { line[k].distance(line[k - 1]) } else { 0.0 }; s }).collect();
            along.into_iter().zip(offset_path(&line, off)).collect::<Vec<(f32, Vec2)>>()
        });
        let mut last: Option<(Vec2, [f32; 2])> = None;
        for p in edges[0].windows(2) {
            for q in edges[1].windows(2) {
                let (d, e, w) = (p[1].1 - p[0].1, q[1].1 - q[0].1, q[0].1 - p[0].1);
                let den = d.perp_dot(e);
                if den.abs() < 1e-6 {
                    continue;
                }
                let (u, v) = (w.perp_dot(e) / den, w.perp_dot(d) / den);
                if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                    let along = [p[0].0 + (p[1].0 - p[0].0) * u, q[0].0 + (q[1].0 - q[0].0) * v];
                    last = last.filter(|l| l.1[0] > along[0]).or(Some((p[0].1 + d * u, along)));
                }
            }
        }
        let (at, along) = last?;
        (at.distance(tip) > 0.02).then_some(Self { at, along, edges })
    }

    /// Arm `k`'s edge between `a` and `b` along it, in that order. (With a bend
    /// right before the farther one: without it a sliver of lawn lay in the road
    /// where a street bends just as its curb begins.)
    pub(super) fn edge(&self, k: usize, a: f32, b: f32) -> Vec<(f32, Vec2)> {
        let (lo, hi) = (a.min(b) + 0.05, a.max(b) - 0.005);
        let mut out: Vec<(f32, Vec2)> = self.edges[k].iter().copied().filter(|(s, _)| *s > lo && *s < hi).collect();
        if b < a {
            out.reverse();
        }
        out
    }
}

impl Corner {
    pub(super) fn ways(&self) -> Ways<'_> {
        Ways { normals: &self.normals, split: self.split }
    }

    /// What the junction's pad reaches out to between the two arms (`pad`),
    /// whose own lanes begin `mouths` along them.
    pub(super) fn pad_between(&self, mouths: [f32; 2]) -> Vec<Vec2> {
        let Some(l) = &self.parted else { return self.pad.clone() };
        let edge = |k: usize, a: f32, b: f32| l.edge(k, a, b).into_iter().map(|e| e.1);
        edge(0, mouths[0], l.along[0]).chain([l.at]).chain(edge(1, l.along[1], mouths[1])).collect()
    }

    /// How far around the corner `p` is, from the one arm (0) to the other (1):
    /// as far as the curb nearest to it, and halfway where the sidewalks of a
    /// sharp fork meet, from whichever of them it was worked out.
    pub(super) fn around(&self, p: Vec2) -> f32 {
        let between = self.split.is_some_and(|s| (p - s.tip).perp_dot(s.on).abs() < 2e-3);
        if between { 0.5 } else { kerb_fraction(&self.kerb, p) }
    }

    /// The fill as it is laid: straight on (`across_from`), in two halves that
    /// meet square to the junction, each on its own arm's slope.
    pub(super) fn fill_parts(&self) -> Vec<Vec<Vec2>> {
        match (&self.kerb[..], &self.fill[..]) {
            ([_, _, _], &[a, m, b, b1, m1, a1]) if self.turn == 0.0 => vec![vec![a, m, m1, a1], vec![m, b, b1, m1]],
            _ => vec![self.fill.clone()],
        }
    }
}

/// How far around a corner's kerb `p` is: the arc-length share (0 at the
/// first arm's end, 1 at the second's) of the kerb point nearest it.
fn kerb_fraction(kerb: &[Vec2], p: Vec2) -> f32 {
    let total: f32 = kerb.windows(2).map(|w| w[0].distance(w[1])).sum();
    if total < 1e-4 {
        return 0.5;
    }
    let (mut best, mut at, mut run) = (f32::MAX, 0.0, 0.0);
    for w in kerb.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let t = if len > 1e-6 { ((p - a).dot(b - a) / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
        let d = p.distance(a.lerp(b, t));
        if d < best {
            best = d;
            at = run + t * len;
        }
        run += len;
    }
    (at / total).clamp(0.0, 1.0)
}

/// Every junction corner, and how far each run's kerb on each side stays
/// back from its end to meet it.
pub(crate) struct Corners {
    pub by_node: BTreeMap<u32, Vec<Corner>>,
    /// (run, at its start, the run's +1 side) → distance from the node
    /// along the run where that kerb begins.
    pub trims: HashMap<(usize, bool, bool), f32>,
}

/// Is a closed polygon free of self-crossings?
pub(super) fn simple_polygon(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let o = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
    let crosses = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
        let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    };
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if crosses(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}

/// The longest straight a corner's rounding takes from each kerb
/// (`nd_sim::walk::CORNER_TANGENT_MAX`, which sets the crosswalks back by it).
pub(super) const CORNER_TANGENT_MAX: f32 = nd_sim::walk::CORNER_TANGENT_MAX;

/// The line `a`-`b` past a `node`, with the point of it square to the node:
/// there the heights of the two arms it joins meet. [r45-crowd] The far side
/// of a T was laid straight on from the one arm to the other, asphalt, curb
/// and sidewalk: at the foot of a climb up to half a meter over the street,
/// and over the feet of the people and the wheels of the cars on it.
pub(super) fn across_from(node: Vec2, a: Vec2, b: Vec2) -> Vec<Vec2> {
    vec![a, nd_sim::roads::project_on_segment(node, a, b).1, b]
}

impl ArmEnd {
    /// The way it leaves the node by.
    fn leaves(&self) -> Vec2 {
        (self.path[1] - self.path[0]).normalize_or_zero()
    }

    /// The way `n` from the point `p` of its path into the block as its own curb
    /// has it (`StreetCtx::curb`): on a circle square to that and not to the
    /// chord there. (A slit as wide as a finger lay across the sidewalk at every
    /// corner of a traffic circle.)
    fn square(&self, p: Vec2, n: Vec2) -> Vec2 {
        let out = self.around.map(|c| (p - c).normalize_or(n));
        out.map_or(n, |o| if o.dot(n) < 0.0 { -o } else { o })
    }
}

/// Do `a` and `b` go on into one another, bending by less than 60 degrees (a
/// joint, the far side of a T), so that the curb between them
/// needs hardly any room of its own?
fn through(a: &ArmEnd, b: &ArmEnd) -> bool {
    a.leaves().dot(b.leaves()) < -0.5
}

/// [r45-crew] The curb between two arms of different widths that go on into one
/// another, bending by up to 60 degrees: the wider street's as far as the joint,
/// and from there in to the narrower one's, over `nd_sim::walk::curb_taper` (or
/// on to where the two lines cross, where that comes first). Rounded off like any
/// corner (below) the curbs ran on to where their lines cross, 16 m off at a
/// bend of 30 degrees and 35 m at a slight one: on the inside grass lay between
/// the narrower street and its curb, on the outside the sidewalk stood across
/// the wider street's lanes, once as far as the middle of the road.
fn widening(a: &ArmEnd, b: &ArmEnd, base: f32, lim: [f32; 2]) -> Option<(Corner, f32, f32)> {
    let (ta, tb) = (a.leaves(), b.leaves());
    if (a.hw - b.hw).abs() <= 0.5 || ta.dot(tb) >= -0.5 {
        return None;
    }
    let here = a.path[0];
    // Into the block: square to each arm, and between the two.
    let (na, nb) = (ta.perp(), -tb.perp());
    let w = (na + nb).normalize_or_zero();
    let half = w.dot(na);
    // The wider arm and the narrower: which it is, its way out, the way into
    // the block, how far its curb may stay back.
    let from_a = (a, ta, na, lim[0]);
    let from_b = (b, tb, nb, lim[1]);
    let a_wide = a.hw > b.hw;
    let ((wide, tw, _, lim_w), (narrow, tn, on, lim_n)) = if a_wide { (from_a, from_b) } else { (from_b, from_a) };
    let dw = wide.hw - narrow.hw;
    // Where the two carriageways end at the joint, on this side.
    let [cw, cn] = [wide.hw, narrow.hw].map(|h| here + w * (h / half));
    let [mw, mn] = [(cw, tw), (cn, tn)].map(|(p, t)| (p - here).dot(t));
    let long = nd_sim::walk::curb_taper(dw).min(lim_n - mn);
    if long < 1.0 {
        return None;
    }
    // The curb's one bend: at the joint, or where the wider street's line
    // meets the narrower one's before the taper would.
    let closing = tw.dot(on);
    let cross = (closing > 1e-3).then(|| cw - tw * (dw / closing)).filter(|x| (*x - cn).dot(tn) < long);
    let knee = cross.unwrap_or(cw);
    let radius = (0.6 * narrow.hw).clamp(3.0, 6.0);
    // Its round takes this much of either side of it.
    let round = |x: f32| (radius * (x * 0.5).tan()).min(CORNER_TANGENT_MAX);
    let mut back = [mw + 0.6, mn + long];
    if cross.is_some() {
        back[1] = (knee - here).dot(tn) + round(tw.perp_dot(-tn).abs().asin()) + 0.3;
    } else {
        let taper = (cn + tn * long - knee).normalize_or_zero();
        back[0] += round((-tw).perp_dot(taper).abs().min(1.0).asin());
    }
    let (ew, en) = (back[0].max(base.min(lim_w)), back[1].max(base.min(lim_n)));
    if ew > lim_w || en > lim_n {
        return None;
    }
    let (ea, eb) = if a_wide { (ew, en) } else { (en, ew) };
    let ((pa, da), (pb, db)) = (point_along(&a.path, ea), point_along(&b.path, eb));
    let (na, nb) = (da.perp(), -db.perp());
    let (ka, kb) = (pa + na * a.hw, pb + nb * b.hw);
    // The curb from `a` to `b`, the block on its right, its bend rounded off.
    let ([d0, d1], [l0, l1]) = ([(knee - ka).normalize_or_zero(), (kb - knee).normalize_or_zero()], [ka.distance(knee), kb.distance(knee)]);
    let turn = d0.perp_dot(d1).atan2(d0.dot(d1));
    let across = (-d0.perp() - d1.perp()).normalize_or(-d0.perp());
    let (mut kerb, mut normals) = (vec![ka], vec![na]);
    let td = (radius * (turn.abs() * 0.5).tan()).min(l0 * 0.8).min(l1 * 0.8);
    let bent = turn.abs() > 0.1 && td > 0.05;
    if bent {
        let r = td / (turn.abs() * 0.5).tan();
        let first = knee - d0 * td;
        let center = first + d0.perp() * r * turn.signum();
        let steps = (turn.abs() / 0.21).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let q = center + Vec2::from_angle(turn * k as f32 / steps as f32).rotate(first - center);
            kerb.push(q);
            normals.push((q - center).normalize_or_zero() * turn.signum());
        }
    } else {
        kerb.push(knee);
        normals.push(across);
    }
    kerb.push(kb);
    normals.push(nb);
    // Asphalt from the narrower carriageway's edge out to the curb: along that
    // edge from the joint, and back along the curb to the wider one's corner.
    let mut apron = vec![cn];
    let round: Vec<Vec2> = if a_wide { kerb[1..].iter().rev().copied().collect() } else { kerb[..kerb.len() - 1].to_vec() };
    // (Round points of a bend away from the block lie on the wider street.)
    let round = if bent && turn > 0.0 { vec![round[0], knee] } else { round };
    let from = if cross.is_some() { &round[1..] } else { &round[..] };
    let reach = (from[0] - here).dot(tn);
    let side = if a_wide { -narrow.hw } else { narrow.hw };
    let line = part(&narrow.path, 0.0, en);
    let edge = offset_path(&line, side);
    apron.extend(edge.iter().take(edge.len().saturating_sub(1)).skip(1).copied().filter(|p| (*p - cn).dot(tn) > 0.05 && (*p - here).dot(tn) < reach - 0.05));
    apron.extend_from_slice(from);
    if apron[apron.len() - 1].distance(cw) > 0.02 {
        apron.push(cw);
    }
    // The paving behind the curb, as wide as the sidewalks it joins.
    let lean = across.dot(-d0.perp()).max(0.5);
    let back: Vec<Vec2> = kerb.iter().zip(&normals).map(|(p, n)| *p + *n * CORNER_RIBBON).collect();
    let rim = vec![kb + nb * SIDEWALK, knee + across * (SIDEWALK / lean), ka + na * SIDEWALK];
    let with = |rim: &[Vec2]| back.iter().chain(rim).copied().collect::<Vec<_>>();
    let wedge = beside_a_road([(a, ka, da, na), (b, kb, db, nb)], &back);
    let tries = [rim.clone(), vec![rim[0], rim[2]]].into_iter().map(|r| (with(&r), r));
    let (fill, rim) = wedge.into_iter().chain(tries).find(|(f, _)| simple_polygon(f)).unwrap_or_default();
    let pad = if a_wide { vec![cw, cn] } else { vec![cn, cw] };
    Some((Corner { kerb, normals, apron, pad, fill, rim, arms: [(a.run, a.start, a.seg), (b.run, b.start, b.seg)], turn: 0.0, stub: false, split: None, parted: None }, ea, eb))
}

/// [r45-crew] The paving behind the curb from arm `a` to arm `b` (whose ribbon's
/// inner edge is `back`) where one of the two is a road for cars only: along that
/// one to where the back of the other's sidewalk meets it. Cut off square there, a
/// corner of the sidewalk lay bare. Each arm with where its curb begins, its way
/// out there and the way into the block. The outline, and its far edge from `b`
/// to `a`.
fn beside_a_road(arms: [(&ArmEnd, Vec2, Vec2, Vec2); 2], back: &[Vec2]) -> Option<(Vec<Vec2>, Vec<Vec2>)> {
    let [(a, ka, ta, na), (b, kb, tb, nb)] = arms;
    // From the back `o` of the street's sidewalk along the line it goes on in, the
    // block at `n`, to the other road's curb (from `q` along `e`) and back along
    // that; or, where that curb begins farther out already (at a sharp corner), to
    // the end of its ribbon, which goes into the block along `m`.
    let edge = |o: Vec2, n: Vec2, q: Vec2, e: Vec2, m: Vec2| {
        let (left, along, square) = ((o - q).dot(n), e.dot(n), m.dot(n));
        if (0.05..12.0).contains(&(left / along)) {
            return Some(vec![o, q + e * (left / along), q]);
        }
        let depth = (left.min(0.0) / square).max(0.0);
        (left < 0.05 && square < -0.05 && depth < CORNER_RIBBON - 0.05).then(|| vec![o, q + m * depth])
    };
    let (rim, o, n) = if !b.pave_cw {
        let o = ka + na * SIDEWALK;
        (edge(o, na, kb, tb, nb)?.into_iter().rev().collect::<Vec<_>>(), o, na)
    } else if !a.pave_ccw {
        let o = kb + nb * SIDEWALK;
        (edge(o, nb, ka, ta, na)?, o, nb)
    } else {
        return None;
    };
    // (Where the ribbon along that road reaches past the sidewalk's back, only
    // as far as that.)
    let within = |q: &Vec2| *q - n * ((*q - o).dot(n) + 0.01).max(0.0);
    Some((back.iter().map(within).chain(rim.iter().copied()).collect(), rim))
}

/// The corner between arm `i` of the `arms` at a junction and the next one
/// counter-clockwise, their kerbs beginning no nearer than `base` to it, nor
/// farther than `lim` along each. The kerb is rounded with a radius of 3 to 6 m by the size of
/// the roads, and each arm's kerb is set back as far as the round needs: the
/// junction's crosswalks then meet the curve itself, as they do at a real corner.
/// Returns the corner and the two set-backs, or `None` where the arms are
/// too close in angle (or too short) to round off. Between two arms alone (a
/// plain joint) nothing but the two streets themselves paves the ground within
/// the curbs.
pub(super) fn corner_between(arms: &[ArmEnd], i: usize, base: f32, lim: [f32; 2]) -> Option<(Corner, f32, f32)> {
    let after = (i + 1) % arms.len();
    let (a, b, joint) = (&arms[i], &arms[after], arms.len() == 2);
    // (Not where a third street goes the same way as the narrower one and its
    // lanes still take up the room: the curb runs along those first.)
    let taken = |p: Vec2| {
        let others = arms.iter().enumerate().filter(|(k, _)| *k != i && *k != after);
        others.map(|(_, c)| (c.hw, p - c.path[0], c.leaves())).any(|(hw, q, on)| q.dot(on) > 0.0 && on.perp_dot(q).abs() < hw - 0.05)
    };
    if let Some(corner) = widening(a, b, base, lim).filter(|c| !c.0.kerb.iter().any(|p| taken(*p))) {
        return Some(corner);
    }
    // [r45-crew] (On an arm shorter than that, between two junctions side by
    // side, from as far out as it may: it had no curb and no sidewalk at all.)
    let [lim_a, lim_b] = lim;
    let narrow = a.hw.min(b.hw);
    let mut r = (0.6 * narrow).clamp(3.0, 6.0);
    for _ in 0..5 {
        let (mut ea, mut eb) = (base.min(lim_a), base.min(lim_b));
        for step in 0..5 {
            let (pa, ta) = point_along(&a.path, ea);
            let (pb, tb) = point_along(&b.path, eb);
            let (na, nb) = (Vec2::new(-ta.y, ta.x), Vec2::new(tb.y, -tb.x));
            let (qa, qb) = (a.square(pa, na), b.square(pb, nb));
            let (ka, kb) = (pa + qa * a.hw, pb + qb * b.hw);
            let den = ta.perp_dot(tb);
            let mut kerb: Vec<Vec2>;
            let mut normals: Vec<Vec2>;
            let mut apron = Vec::new();
            let (mut split, mut parted) = (None, None);
            let turn;
            if den.abs() < 0.05 {
                if ta.dot(tb) > 0.0 {
                    return None; // two arms leaving the same way
                }
                // Straight on (a T's through side): the kerbs simply join.
                // (Where the road narrows, `widening`; on arms too short for
                // that, straight across with the asphalt filled out to it.)
                let dw = a.hw - b.hw;
                if dw.abs() > 0.5 {
                    let node = pa - ta * ea;
                    apron = if dw > 0.0 { vec![ka, node + na * a.hw, node + nb * b.hw, kb] } else { vec![kb, node + nb * b.hw, node + na * a.hw, ka] };
                }
                // [r45-crowd] With a point square to the junction, where the
                // two arms' heights meet (`across_from`).
                kerb = across_from(pa - ta * ea, ka, kb);
                normals = vec![qa, (na + nb).normalize_or(na), qb];
                turn = 0.0;
            } else {
                let w = kb - ka;
                let (sa, sb) = (w.perp_dot(tb) / den, w.perp_dot(ta) / den);
                let x = ka + ta * sa;
                let (u1, u2) = (-ta, tb);
                turn = u1.perp_dot(u2).atan2(u1.dot(u2));
                // [r45-crew] (Around the outside of a bend the two lines cross
                // beside the node. Farther out on one of the arms, where a much
                // narrower one leaves it at a slight angle, the curb would run
                // across the wider one's lanes: at a highway's ramp the sidewalk
                // lay on one for 30 m.)
                if turn > 0.0 && (a.hw - b.hw).abs() > 0.5 && (ea + sa).max(eb + sb) > 2.0 {
                    return None;
                }
                // A corner wrapping round the junction (the outside of a Y)
                // is rounded no wider than the roads, or it would cut into
                // their carriageways.
                let rr = if turn < 0.0 { r } else { r.min(narrow) };
                // The nose of a sharp fork is rounded tightly: at 25 degrees
                // a 3 m radius runs 13 m along each kerb.
                let rr = rr.min(CORNER_TANGENT_MAX / (turn.abs() * 0.5).tan().max(1e-3));
                let td = rr * (turn.abs() * 0.5).tan();
                // Behind a round tighter than the ribbon is deep the ribbon's inner
                // edges meet farther out than the round begins: to there, if there
                // is room, and a meter on, over which the paving comes to the height
                // of each street.
                let tight = turn < 0.0 && rr < CORNER_RIBBON;
                let full = CORNER_RIBBON * (turn.abs() * 0.5).tan();
                let room = if tight { full + 1.0 } else { td };
                let out = [(ea, sa, lim_a), (eb, sb, lim_b)].map(|(e, s, lim)| (e + (s + room).max(0.0)).min(lim).max(e + (s + td).max(0.0)));
                if (out[0] > ea + 0.02 || out[1] > eb + 0.02) && step < 4 {
                    [ea, eb] = out;
                    if ea > lim_a || eb > lim_b {
                        break;
                    }
                    continue;
                }
                if tight {
                    split = Some(Split { tip: x, on: (ta + tb).normalize_or_zero(), round: rr });
                }
                let (ti, tj) = (x + ta * td, x + tb * td);
                kerb = vec![ka];
                normals = vec![qa];
                if tight && sa + full < -0.02 {
                    kerb.push(x + ta * full);
                    normals.push(na);
                }
                let round = kerb.len();
                kerb.push(ti);
                normals.push(na);
                let centre = ti + Vec2::new(-u1.y, u1.x) * rr * turn.signum();
                let steps = (turn.abs() / 0.21).ceil().max(1.0) as usize;
                for k in 1..steps {
                    let q = centre + Vec2::from_angle(turn * k as f32 / steps as f32).rotate(ti - centre);
                    kerb.push(q);
                    // Toward the centre round an ordinary corner, away from
                    // it round one wrapping the junction.
                    normals.push((q - centre).normalize_or_zero() * turn.signum());
                }
                kerb.push(tj);
                normals.push(nb);
                let rounded = kerb[round..].to_vec();
                if tight && sb + full < -0.02 {
                    kerb.push(x + tb * full);
                    normals.push(nb);
                }
                kerb.push(kb);
                normals.push(qb);
                // [r45-crew] Up to the curb from where the two streets' own lanes
                // part, along their edges: where one of them bends on its way out
                // the curb lines meet elsewhere, and a wedge of lawn up to 20
                // square meters lay in the road, most of all beside the exits of
                // roundabouts.
                if turn < 0.0 {
                    parted = Parted::of(a, b, [ea, eb], x);
                }
                let along = parted.as_ref().map(|l| {
                    let edge = |k: usize, from: f32, to: f32| l.edge(k, from, to).into_iter().map(|e| e.1);
                    // (To the round and not along the curb's straight ends, on
                    // the lines of the edges' last pieces: doubling back on
                    // itself the outline crossed itself by a rounding error, at
                    // every circle.)
                    let round = rounded.iter().copied();
                    let mut line: Vec<Vec2> = std::iter::once(l.at).chain(edge(0, l.along[0], ea)).chain(round).chain(edge(1, eb, l.along[1])).collect();
                    line.dedup_by(|p, q| p.distance(*q) < 0.02);
                    line
                });
                match along.filter(|line| simple_polygon(line)) {
                    Some(line) => apron = line,
                    None => {
                        parted = None;
                        if turn < 0.0 && td > 0.05 {
                            apron.push(x);
                            apron.extend(rounded);
                        }
                    }
                }
            }
            if ea > lim_a || eb > lim_b {
                break;
            }
            // Points closer than 2 cm are one (Ti is often the kerb's start).
            let mut k = 1;
            while k < kerb.len() {
                if kerb[k].distance(kerb[k - 1]) < 0.02 {
                    let at = if k == kerb.len() - 1 { k - 1 } else { k };
                    kerb.remove(at);
                    normals.remove(at);
                } else {
                    k += 1;
                }
            }
            if kerb.len() < 2 {
                return None;
            }
            // [r45-crew] Around the outside of a sharp bend between two streets
            // their carriageways end square to each, a corner of the road open
            // between them.
            if joint && turn > 0.0 && !through(a, b) {
                apron = std::iter::once(a.path[0]).chain(kerb.iter().copied()).collect();
            }
            let (oa, ob) = (pa + qa * (a.hw + SIDEWALK), pb + qb * (b.hw + SIDEWALK));
            let mut back: Vec<Vec2> = kerb.iter().zip(&normals).map(|(p, n)| Ways { normals: &normals, split }.reach(*p, *n, CORNER_RIBBON)).collect();
            if let Some(Split { tip, on, .. }) = split {
                // From where the inner edges meet; what lies nearer to the tip is
                // the ribbons'.
                let meet = tip + on * (CORNER_RIBBON / on.perp_dot(ta).abs().max(1e-3));
                back = vec![back[0], meet, back[back.len() - 1]];
                back.dedup_by(|a, b| a.distance(*b) < 0.02);
            }
            let mut rim = if den.abs() < 0.05 { across_from(pa - ta * ea, ob, oa) } else { vec![ob] };
            if den.abs() >= 0.05 {
                let w = ob - oa;
                let (sa, sb) = (w.perp_dot(tb) / den, w.perp_dot(ta) / den);
                // Where the arms' back edges meet. At an acute corner that
                // is a little out past where their own pavements begin (the
                // two pavements run into each other there anyway); much
                // further and the fill stops short at the arms' ends.
                if sa <= 6.0 && sb <= 6.0 {
                    rim.push(oa + ta * sa);
                }
                rim.push(oa);
            }
            // The fill's far edge: the arms' back edges to where they meet;
            // where they cross before that (a sharp corner), just the point
            // they meet at; failing both, straight across. Behind the tip of a
            // very sharp fork, where that is far off, as far as both arms' own
            // sidewalks have begun.
            let mut tries = vec![rim.clone()];
            if rim.len() == 3 {
                tries.push(vec![rim[1]]);
                tries.push(vec![rim[0], rim[2]]);
            } else if let Some(Split { tip, on, .. }) = split {
                let begun = [(ka, ta), (kb, tb)].map(|(k, t)| (k - tip).dot(t) / on.dot(t).max(0.1));
                tries.push(vec![tip + on * begun[0].max(begun[1])]);
            }
            let with = |rim: &[Vec2]| back.iter().chain(rim.iter()).copied().collect::<Vec<_>>();
            let wedge = beside_a_road([(a, ka, ta, qa), (b, kb, tb, qb)], &back);
            let (fill, rim) = wedge.into_iter().chain(tries.into_iter().map(|r| (with(&r), r))).find(|(f, _)| simple_polygon(f)).unwrap_or_default();
            let pad = if turn > 0.0 { kerb.clone() } else if turn < 0.0 { apron.iter().take(1).copied().collect() } else { Vec::new() };
            let corner = Corner { kerb, normals, apron, pad, fill, rim, arms: [(a.run, a.start, a.seg), (b.run, b.start, b.seg)], turn, stub: false, split, parted };
            return Some((corner, ea, eb));
        }
        r *= 0.6;
    }
    None
}

/// The corners of every junction (and of every node where two different
/// streets meet end to end) between roads with pavements: highways, ramps,
/// tunnels and footpaths have none, and a small roundabout's ring has one only
/// round its outside. ([r45-crew] A big one has them on its inside as well: the
/// sidewalk there ran on across every street that joined from the middle.)
pub(super) fn junction_corners(roads: &RoadNetwork, net: &LaneNetwork, runs: &[Run]) -> Corners {
    let mut ends: BTreeMap<u32, Vec<ArmEnd>> = BTreeMap::new();
    let pave = |sid: SegmentId| {
        let s = roads.segment(sid);
        s.is_street() && !s.is_motorway() && !s.tunnel
    };
    for (ri, run) in runs.iter().enumerate() {
        let n = run.points.len();
        if run.kind != RoadKind::Street || n < 2 {
            continue;
        }
        for start in [true, false] {
            let (node, path, seg) = if start {
                (run.start_node, run.points.clone(), segment_between(roads, run.nodes[0], run.nodes[1]))
            } else {
                (run.end_node, run.points.iter().rev().copied().collect::<Vec<_>>(), segment_between(roads, run.nodes[n - 1], run.nodes[n - 2]))
            };
            let Some(seg) = seg else { continue };
            let sg = roads.segment(seg);
            let hw = sg.half_width();
            let (mut ccw, mut cw) = (pave(seg), pave(seg));
            let ring = if sg.ring { roads.ring_of_segment(seg).and_then(|k| roads.rings.get(k)) } else { None };
            // (A circle's arm bends as it is drawn, not from node to node.)
            let path = ring.map_or(path.clone(), |r| super::runs::arc_points(&path, r.center, r.radius));
            let d = (path[1] - path[0]).normalize_or_zero();
            if d == Vec2::ZERO {
                continue;
            }
            match ring {
                // Only the outside of a small roundabout has a sidewalk; its
                // inside is the mountable apron.
                Some(ring) if ring.radius < super::draw::BIG_RING_RADIUS => {
                    let probe = path[0] + Vec2::new(-d.y, d.x) * hw;
                    ccw = ccw && probe.distance(ring.center) > ring.radius;
                    cw = cw && !ccw;
                }
                None if sg.ring => (ccw, cw) = (false, false),
                _ => {}
            }
            let stub = (sg.ramp || sg.is_motorway()) && !sg.tunnel && !sg.ring && !sg.is_highway();
            ends.entry(node.0).or_default().push(ArmEnd { run: ri, start, seg, path, hw, pave_ccw: ccw, pave_cw: cw, stub, around: ring.map(|r| r.center), ang: d.y.atan2(d.x) });
        }
    }
    ends.values_mut().for_each(|arms| arms.sort_by(|x, y| x.ang.total_cmp(&y.ang).then(x.run.cmp(&y.run)).then(x.start.cmp(&y.start))));
    // The corners to be: at which node, between which arm and the next.
    let next = |arms: &[ArmEnd], i: usize| (i + 1) % arms.len();
    let pairs: Vec<(u32, usize)> = ends
        .iter()
        .filter(|(_, arms)| arms.len() > 1)
        .flat_map(|(&node, arms)| {
            let meet = move |&i: &usize| {
                let (a, b) = (&arms[i], &arms[next(arms, i)]);
                // Two pavements meet round the corner; a pavement next to a
                // link without any rounds onto the link and ends, so the
                // corner is not left bare either way.
                (a.pave_ccw && b.pave_cw) || (a.pave_ccw && b.stub) || (a.stub && b.pave_cw)
            };
            (0..arms.len()).filter(meet).map(move |i| (node, i))
        })
        .collect();
    // A side of a run by one of its ends: the counter-clockwise side of the way
    // out is the run's +1 side where the run starts here, its -1 side where it
    // ends.
    let side = |m: &ArmEnd, ccw: bool| (m.run, m.start, m.start == ccw);
    type Side = (usize, bool, bool);
    // [r45-crew] Two pieces of one circle need none between them: their curbs run
    // on around it. (A corner there was as good as straight: a strip of grass lay
    // between it and the lanes, and a slit across the sidewalk at both its ends.)
    let circle = |a: &ArmEnd, b: &ArmEnd| roads.ring_of_segment(a.seg).is_some_and(|k| roads.ring_of_segment(b.seg) == Some(k));
    // Nor a street that goes on as a narrower road for cars only: its curb ends
    // at the joint, where the taper of the lanes has a barrier of its own.
    let tapered = |node: u32| matches!(&ends[&node][..], [a, b] if super::runs::lane_taper_at(roads, runs, NodeId(node), &[a.seg, b.seg]).is_some());
    let corner = |node: u32, i: usize, least: bool, room: &dyn Fn(Side, f32) -> f32| {
        let arms = &ends[&node];
        let (a, b) = (&arms[i], &arms[next(arms, i)]);
        if circle(a, b) || tapered(node) {
            return None;
        }
        let base = if least { 0.0 } else { net.node_radius.get(node as usize).copied().unwrap_or(4.0) + 0.6 };
        // A fork at a sharp angle needs its corner far out: the kerb lines of
        // two streets 25 degrees apart meet 20-odd metres from the node. The
        // corner is only refused where it would reach past most of either arm.
        let lim = [(a, true), (b, false)].map(|(m, ccw)| room(side(m, ccw), path_length(&m.path)).min(base + 100.0));
        let (corner, ea, eb) = corner_between(arms, i, base, lim)?;
        Some((Corner { stub: !(a.pave_ccw && b.pave_cw), ..corner }, [(side(a, true), ea), (side(b, false), eb)]))
    };
    // [r45-crew] Where a street only goes on (the far side of a T) its curb
    // needs hardly any room: on a short link between two junctions the corner at
    // the other end gets the rest, and it gets what that leaves. With half the
    // link each, 11 m of street had no curb and no sidewalk on either side.
    let (on, around): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|&(node, i)| {
        let (a, b) = (&ends[&node][i], &ends[&node][next(&ends[&node], i)]);
        through(a, b) || circle(a, b) || tapered(node)
    });
    // (None where the curb runs straight on: it needs no room, nor a corner.)
    let straight = |node: u32, i: usize| {
        let arms = &ends[&node];
        [(side(&arms[i], true), 0.0f32), (side(&arms[next(arms, i)], false), 0.0)]
    };
    let far = |(run, start, s): Side| (run, !start, s);
    let least: HashMap<Side, f32> = on.iter().flat_map(|&(node, i)| corner(node, i, true, &|_, len| len * 0.5).map_or(straight(node, i), |c| c.1)).collect();
    // Otherwise each gets, where both fit, all that the other one leaves (the
    // tip of a sharp fork lies far out), and where they do not, its part of the
    // street by what it needs: the corners at the two ends never overlap.
    // (Nothing known of the other end: as much as most take, or at a street's
    // end what its curb stays back.)
    let need: HashMap<Side, f32> = around.iter().filter_map(|&(node, i)| corner(node, i, false, &|_, len| len)).flat_map(|c| c.1).collect();
    let unknown = |(run, start, _): Side| {
        let n = if start { runs[run].start_node } else { runs[run].end_node };
        let alive = roads.node(n).segments.iter().filter(|&&s| roads.segment(s).alive).count();
        match (ends.get(&n.0).map_or(0, |arms| arms.len()), alive) {
            (1, 1) => 0.0,
            (1, _) => net.node_radius.get(n.0 as usize).copied().unwrap_or(4.0) + 0.6,
            _ => 12.0,
        }
    };
    let shared = |at: Side, len: f32| {
        let other = need.get(&far(at)).copied().unwrap_or_else(|| unknown(far(at)));
        let part = match need.get(&at) {
            Some(own) if own + other <= len => len - other,
            Some(own) => len * own / (own + other).max(0.1),
            None => len * 0.5,
        };
        least.get(&far(at)).map_or(part, |t| len - t)
    };
    let mut made: Vec<((u32, usize), Corner)> = Vec::new();
    let mut trims: HashMap<Side, f32> = HashMap::new();
    for (node, i) in around {
        if let Some((corner, back)) = corner(node, i, false, &shared) {
            trims.extend(back);
            made.push(((node, i), corner));
        }
    }
    let left = trims.clone();
    for (node, i) in on {
        match corner(node, i, false, &|at, len| left.get(&far(at)).map_or(len * 0.5, |t| len - t)) {
            Some((corner, back)) => {
                trims.extend(back);
                made.push(((node, i), corner));
            }
            None => trims.extend(straight(node, i)),
        }
    }
    made.sort_by_key(|m| m.0);
    let mut out = Corners { by_node: BTreeMap::new(), trims };
    for ((node, _), corner) in made {
        out.by_node.entry(node).or_default().push(corner);
    }
    out
}

/// A pole meant to stand on the pavement by a junction, moved back behind
/// a corner's kerb (by `clear`) if the rounded corner left it in the road.
pub(super) fn behind_kerb(p: Vec2, corners: Option<&Vec<Corner>>, clear: f32) -> Vec2 {
    let mut best: Option<(f32, Vec2)> = None;
    for corner in corners.into_iter().flatten() {
        for w in corner.kerb.windows(2) {
            let v = (w[1] - w[0]).normalize_or_zero();
            if v == Vec2::ZERO {
                continue;
            }
            let (_, q) = nd_sim::roads::project_on_segment(p, w[0], w[1]);
            let dist = p.distance(q);
            if dist > 4.0 || best.is_some_and(|(d, _)| d <= dist) {
                continue;
            }
            // The pavement is on the kerb's right.
            let block = Vec2::new(v.y, -v.x);
            best = Some((dist, if (p - q).dot(block) < clear { q + block * clear } else { p }));
        }
    }
    best.map(|(_, q)| q).unwrap_or(p)
}
