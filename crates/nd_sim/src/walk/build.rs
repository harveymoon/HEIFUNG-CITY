//! Building the walk graph: pavements round every block, crossings at
//! junctions and midblock, lot gates, and the player's crossing upgrades.

use super::*;

/// Can people walk through this lot to the next one?
pub fn walkable_through(lot: &Lot, land_value: &LandValue) -> bool {
    let tier = Tier::for_land_value(land_value.at(lot.center));
    match lot.land_use {
        LandUse::Industrial => false,
        LandUse::Residential => tier != Tier::High,
        _ => true,
    }
}

/// [waterfront] May two neighbouring lots share a gate? A public beach is
/// reached from a street or path it fronts, or through a park next to
/// it, never across a private lot.
pub fn beach_gate_ok(a: &Lot, b: &Lot) -> bool {
    !(a.shore.beach || b.shore.beach) || (a.land_use == LandUse::Park && b.land_use == LandUse::Park)
}

pub(super) fn pos_key(p: Vec2, q: Vec2) -> [u32; 4] {
    [p.x.to_bits(), p.y.to_bits(), q.x.to_bits(), q.y.to_bits()]
}

/// A stop along one side of a street: a lot front or a mid-block zebra.
pub(super) enum Stop {
    Lot(LotId),
    Zebra(usize),
}

pub(super) type End = (u32, SegmentId, i8);

impl WalkGraph {
    pub(crate) fn add_node(&mut self, pos: Vec2, lot: Option<LotId>) -> u32 {
        self.nodes.push(WalkNode { pos, lot, near: Vec::new(), level: 0.0, deck: false, lifted: false, on: None, side: None });
        self.adj.push(Vec::new());
        (self.nodes.len() - 1) as u32
    }

    pub(crate) fn link(&mut self, a: u32, b: u32, interior: bool) {
        self.link_kind(a, b, interior, false);
    }

    pub(super) fn link_kind(&mut self, a: u32, b: u32, interior: bool, park: bool) {
        self.forget_routes();
        if a == b {
            return;
        }
        let len = self.nodes[a as usize].pos.distance(self.nodes[b as usize].pos).max(0.05);
        self.adj[a as usize].push(WalkEdge { to: b, len, interior, park, cross: NO_CROSSING, raised: false, gate: false });
        self.adj[b as usize].push(WalkEdge { to: a, len, interior, park, cross: NO_CROSSING, raised: false, gate: false });
    }

    /// Join two pavement nodes across a street.
    pub(super) fn link_cross(&mut self, a: u32, b: u32, segment: SegmentId, node: Option<NodeId>, kind: CrossingKind, roads: &RoadNetwork) {
        self.forget_routes();
        if a == b {
            return;
        }
        let (pa, pb) = (self.nodes[a as usize].pos, self.nodes[b as usize].pos);
        // The middle on the street's centre line.
        let (s0, s1) = roads.segment_points(segment);
        let mid = geom::project_on_segment((pa + pb) * 0.5, s0, s1).1;
        let k = self.crossings.len() as u32;
        let sg = roads.segment(segment);
        let lanes = sg.lanes_fwd.saturating_add(sg.lanes_bwd);
        self.crossings.push(Crossing { a, b, segment, node, arm: segment, kind, mid, button: false, bridged: false, closed: false, ramp: false, shut: false, ring: false, lanes, near_bridge: false });
        let len = pa.distance(pb).max(0.05);
        self.adj[a as usize].push(WalkEdge { to: b, len, interior: false, park: false, cross: k, raised: false, gate: false });
        self.adj[b as usize].push(WalkEdge { to: a, len, interior: false, park: false, cross: k, raised: false, gate: false });
    }

    /// A junction of three or more streets: a crosswalk across every arm
    /// (none over a highway), and the pavements of neighbouring arms meet
    /// round the corner between them, with a corner node where the arms
    /// are far apart so nobody cuts through the middle.
    pub(super) fn junction(&mut self, roads: &RoadNetwork, nid: NodeId, centre: Vec2, e: &[End]) {
        struct Arm {
            seg: SegmentId,
            ang: f32,
            ccw: u32,
            cw: u32,
            street: bool,
            place: Option<CrosswalkPlace>,
        }
        let mut segs: Vec<SegmentId> = Vec::new();
        for x in e {
            if !segs.contains(&x.1) {
                segs.push(x.1);
            }
        }
        let mut arms: Vec<Arm> = Vec::new();
        for s in segs {
            let away = roads.away_dir(s, nid);
            let ends: Vec<u32> = e.iter().filter(|x| x.1 == s).map(|x| x.0).collect();
            let place = roads.segment(s).is_street().then(|| crosswalk_place(roads, nid, s));
            let (from, out) = place.map_or((centre, away), |p| (p.mid, p.away));
            let side = |n: &u32| out.perp_dot(self.nodes[*n as usize].pos - from);
            let ccw = *ends.iter().max_by(|x, y| side(x).total_cmp(&side(y))).expect("a node with ends");
            let cw = *ends.iter().min_by(|x, y| side(x).total_cmp(&side(y))).expect("a node with ends");
            arms.push(Arm { seg: s, ang: away.y.atan2(away.x), ccw, cw, street: roads.segment(s).is_street(), place });
        }
        arms.sort_by(|x, y| x.ang.total_cmp(&y.ang).then(x.seg.cmp(&y.seg)));
        let ring = roads.ring_of_node(nid).is_some();
        for arm in &arms {
            if arm.street && arm.ccw != arm.cw && roads.segment(arm.seg).walkable() {
                let on_ring = ring && roads.ring_of_segment(arm.seg).is_some();
                let kind = if on_ring { CrossingKind::Informal } else { CrossingKind::Junction };
                self.link_cross(arm.cw, arm.ccw, arm.place.map_or(arm.seg, |p| p.on), Some(nid), kind, roads);
                if let Some(c) = self.crossings.last_mut() {
                    c.ring = on_ring;
                    c.arm = arm.seg;
                }
            }
        }
        // [ped-highway] Slip roads joining here have no pavements and no
        // painted crosswalk: a corner whose way round passes the mouth of
        // one crosses it there, unmarked (the walker finds a gap), rather
        // than as a plain pavement edge laid over its carriageway.
        let slips: Vec<(f32, SegmentId)> = roads
            .node(nid)
            .segments
            .iter()
            .copied()
            .filter(|&s| {
                let sg = roads.segment(s);
                sg.alive && sg.is_street() && sg.fronts_nothing() && !sg.tunnel
            })
            .map(|s| {
                let away = roads.away_dir(s, nid);
                (away.y.atan2(away.x), s)
            })
            .collect();
        let n = arms.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let gap = (arms[j].ang - arms[i].ang).rem_euclid(std::f32::consts::TAU);
            let gap = if gap <= 1e-4 { std::f32::consts::TAU } else { gap };
            // [r47-cross] The one street with sidewalks where only roads for cars go on (down to a
            // highway in a tunnel): over it at its crosswalk, and no way around its end.
            if i == j && arms[i].street {
                continue;
            }
            let slip = slips.iter().filter(|(ang, _)| {
                let off = (ang - arms[i].ang).rem_euclid(std::f32::consts::TAU);
                off > 1e-4 && off < gap - 1e-4
            });
            if let Some(&(_, s)) = slip.min_by(|x, y| (x.0 - arms[i].ang).rem_euclid(std::f32::consts::TAU).total_cmp(&(y.0 - arms[i].ang).rem_euclid(std::f32::consts::TAU)).then(x.1.cmp(&y.1))) {
                self.link_cross(arms[i].ccw, arms[j].cw, s, Some(nid), CrossingKind::Informal, roads);
                // [walk-crossings] Nobody walks over a slip road's mouth
                // except at a proper crossing: shut until the junction's
                // signals give it walk lights (`World::refresh_crossings`)
                // or the player puts a button or a footbridge there.
                if let Some(c) = self.crossings.last_mut() {
                    c.ramp = true;
                    c.shut = true;
                }
                continue;
            }
            let wide = gap > 2.6;
            let bends = |a: &Arm| a.place.is_some_and(|p| p.on != a.seg);
            let way = if wide || bends(&arms[i]) || bends(&arms[j]) {
                // (Around the end of a footpath, out where it begins.)
                let reach = widest(roads, nid) + BESIDE_CURB + 0.4;
                let around = wide.then(|| centre + Vec2::from_angle(arms[i].ang + gap * 0.5) * reach);
                let on = |a: &Arm| (a.seg, a.place.map_or(a.seg, |p| p.on));
                self.along_the_corner(roads, nid, (arms[i].ccw, on(&arms[i])), (arms[j].cw, on(&arms[j])), around)
            } else {
                self.sidewalk_corner(roads, nid, (arms[i].ccw, arms[i].seg), (arms[j].cw, arms[j].seg)).into_iter().collect()
            };
            let mut last = arms[i].ccw;
            for at in way {
                let c = self.add_node(at, None);
                self.nodes[c as usize].on = way_beside(roads, arm_beside(roads, nid, at), at);
                self.link(last, c, false);
                last = c;
            }
            self.link(last, arms[j].cw, false);
        }
    }

    /// [r47-cross] The way around the corner of junction `nid` between two arms side by side,
    /// where it is wide, or a street comes in on a curve and its crosswalk lies pieces farther
    /// out: from the end `p` of the one's sidewalk in along it, to where it meets the other's,
    /// and out along that to `q`. Each arm by its piece at the junction and the one its crosswalk
    /// is on. Past `around` where one of the two is a footpath. As the curbs are laid there
    /// (`nd_procgen::street`): along each street as far in as the junction's edge, and from
    /// there straight on until they meet.
    fn along_the_corner(&self, roads: &RoadNetwork, nid: NodeId, (p, s): (u32, (SegmentId, SegmentId)), (q, u): (u32, (SegmentId, SegmentId)), around: Option<Vec2>) -> Vec<Vec2> {
        let (p, q) = (self.nodes[p as usize].pos, self.nodes[q as usize].pos);
        let half = |arm: SegmentId| roads.segment(arm).half_width();
        // An arm's middle line from the junction out past its crosswalk.
        let line = |(arm, on): (SegmentId, SegmentId)| -> Vec<Vec2> {
            if !roads.segment(arm).is_street() {
                return Vec::new();
            }
            let mut line = vec![roads.node(nid).pos];
            for x in roads.pieces_from(nid, arm) {
                line.push(roads.node(x.far).pos);
                if x.seg == on {
                    break;
                }
            }
            line
        };
        // That line from `from` meters out on, no farther out than its crosswalk's `end`.
        let start = |line: &[Vec2], end: Vec2, from: f32| from.min(geom::project_on_poly(line, end).map_or(0.0, |x| x.0) - 0.5).max(0.0);
        let cut = |line: &[Vec2], end: Vec2, from: f32| geom::polyline_from(line, start(line, end, from));
        // The middle of the sidewalk on its left (`side` 1) or right, as far out as `end`.
        let walk = |line: &[Vec2], arm: SegmentId, end: Vec2, side: f32| -> Vec<Vec2> {
            let Some(w) = line.windows(2).last() else { return vec![end] };
            let mut walk = geom::offset_polyline(line, side * (half(arm) + BESIDE_CURB));
            walk.pop();
            // (On the inside of a bend the next piece's begins farther out.)
            while walk.len() > 1 && (end - walk[walk.len() - 1]).dot(w[1] - w[0]) <= 0.0 {
                walk.pop();
            }
            walk.push(end);
            walk
        };
        let edge = widest(roads, nid) + JUNCTION_EDGE;
        let (mine, theirs) = (line(s), line(u));
        let (near_a, near_b) = (cut(&mine, p, edge), cut(&theirs, q, edge));
        // In along `a` as far as its piece `i`, around the `corner`, and out along `b` from its
        // piece `j`.
        let way = |a: &[Vec2], i: usize, corner: &[Vec2], j: usize, b: &[Vec2]| -> Vec<Vec2> {
            let bends = |walk: &[Vec2], k: usize| walk[(k + 1).min(walk.len() - 1)..walk.len() - 1].to_vec();
            bends(a, i).into_iter().rev().chain(corner.iter().copied()).chain(bends(b, j)).collect()
        };
        if mine.is_empty() || theirs.is_empty() {
            return way(&walk(&near_a, s.0, p, 1.0), 0, around.as_slice(), 0, &walk(&near_b, u.0, q, -1.0));
        }
        // Straight on from the junction's edge, behind it.
        const BACK: f32 = 60.0;
        let [da, db] = [&near_a, &near_b].map(|l| (l[1] - l[0]).normalize_or_zero());
        let back = |line: &[Vec2], d: Vec2, by: f32| [&[line[0] - d * by], &line[1..]].concat();
        let (a, b) = (walk(&back(&near_a, da, BACK), s.0, p, 1.0), walk(&back(&near_b, db, BACK), u.0, q, -1.0));
        let dw = half(s.0) - half(u.0);
        let [ta, tb] = [&mine, &theirs].map(|l| (l[1] - l[0]).normalize_or_zero());
        // One street that goes on wider or narrower, but where a third one takes up the room at
        // one of the curb's three points: abreast of the junction's edge (the narrower one's not
        // before it is as narrow), and at the joint.
        let taken = |x: Vec2| {
            let others = roads.streets_at(nid).filter(|c| ![s.0, u.0].contains(c)).map(|c| (half(c), roads.away_dir(c, nid)));
            others.into_iter().any(|(half, on)| (x - mine[0]).dot(on) > 0.0 && on.perp_dot(x - mine[0]).abs() < half - 0.05)
        };
        let abreast = |line: &[Vec2], arm: SegmentId, side: f32, x: Vec2| {
            let (at, d) = geom::point_along(line, (x - line[0]).dot((line[1] - line[0]).normalize_or_zero()).max(edge));
            at + d.perp() * side * half(arm)
        };
        let room = || {
            let [x, y] = joint_ends(mine[0], (ta, half(s.0)), (tb, half(u.0)), 1.0);
            ![abreast(&mine, s.0, 1.0, x), if dw > 0.0 { x } else { y }, abreast(&theirs, u.0, -1.0, y)].into_iter().any(taken)
        };
        if dw.abs() > 0.5 && ta.dot(tb) < -0.5 && room() {
            let [x, y] = joint_ends(mine[0], (ta, half(s.0) + BESIDE_CURB), (tb, half(u.0) + BESIDE_CURB), 1.0);
            if x == y {
                return way(&a, 0, &[x], 0, &b);
            }
            // (The narrower one's from the junction's edge on, at the nearest.)
            return if dw > 0.0 {
                let b = walk(&cut(&theirs, q, (y - mine[0]).dot(tb).max(edge)), u.0, q, -1.0);
                way(&a, 0, &[x, b[0]], 0, &b)
            } else {
                let a = walk(&cut(&mine, p, (x - mine[0]).dot(ta).max(edge)), s.0, p, 1.0);
                way(&a, 0, &[a[0], y], 0, &b)
            };
        }
        // At the tip of a sharp corner whoever stands at the one's end stands beside the other street
        // already: along that one from there, or just across the tip.
        let turn = da.perp_dot(db);
        let beside = |x: Vec2, line: &[Vec2], d: Vec2, arm: SegmentId, side: f32| {
            turn > 0.0 && beside_line(&back(line, d, edge), side, x).is_some_and(|(off, _)| off > 0.0 && off < half(arm) + BESIDE_CURB)
        };
        let piece = |walk: &[Vec2], x: Vec2| {
            let far = |k: usize| geom::project_on_segment(x, walk[k], walk[k + 1]).1.distance(x);
            (0..walk.len() - 1).min_by(|&i, &j| far(i).total_cmp(&far(j))).unwrap_or(0)
        };
        match (beside(p, &near_b, db, u.0, -1.0), beside(q, &near_a, da, s.0, 1.0)) {
            (true, true) => return Vec::new(),
            (true, false) => return way(&a, a.len(), &[], piece(&b, p), &b),
            (false, true) => return way(&a, piece(&a, q), &[], b.len(), &b),
            _ => {}
        }
        // Where the two meet, on the pieces of either that the drawn curb runs straight on from.
        // (Two that go straight on into one another meet anywhere, and around the outside of a
        // bend a much narrower one's would run across the wider one's lanes.)
        let from_a = near_a[0] + da.perp() * (half(s.0) + BESIDE_CURB);
        let from_b = near_b[0] - db.perp() * (half(u.0) + BESIDE_CURB);
        let begins = corner_begins([(&mine, half(s.0)), (&theirs, half(u.0))], edge);
        let [(pa, ta), (pb, tb)] = [(&mine, begins[0]), (&theirs, begins[1])].map(|(line, s)| geom::point_along(line, s));
        let (x, y, across) = (pa + ta.perp() * (half(s.0) + BESIDE_CURB), pb - tb.perp() * (half(u.0) + BESIDE_CURB), ta.perp_dot(tb));
        let past = [tb, ta].map(|d| (y - x).perp_dot(d) / across);
        if across.abs() > 0.05 && (across > 0.0 || dw.abs() <= 0.5 || (begins[0] + past[0]).max(begins[1] + past[1]) <= 2.0) {
            // (Which of its pieces that is: so many bends lie before it.)
            let on = |line: &[Vec2], walk: &[Vec2], end: Vec2, s: f32| {
                let (from, mut at) = (start(line, end, edge), 0.0);
                let bends = line.windows(2).filter(|w| {
                    at += w[0].distance(w[1]);
                    at > from && at < s
                });
                bends.count().min(walk.len() - 2)
            };
            return way(&a, on(&mine, &a, p, begins[0]), &[x + ta * past[0]], on(&theirs, &b, q, begins[1]), &b);
        }
        // Nowhere: straight across from the one to the other.
        way(&a, 0, &[from_a, from_b], 0, &b)
    }

    /// [r46-fix] Where the sidewalks of two arms side by side meet, when the
    /// straight line from the end `p` of the one to the end `q` of the other
    /// leaves their paving: where the crosswalks are set far out (a wide
    /// street, a sharp corner across from this one) it went up to 4 m over
    /// the lot at the corner, on a slope down in its ground or through the
    /// end of its wall.
    fn sidewalk_corner(&self, roads: &RoadNetwork, nid: NodeId, (p, s): (u32, SegmentId), (q, u): (u32, SegmentId)) -> Option<Vec2> {
        let (p, q) = (self.nodes[p as usize].pos, self.nodes[q as usize].pos);
        let off = |x: Vec2| {
            let past = [s, u].map(|k| {
                let (a, b) = roads.segment_points(k);
                geom::project_on_segment(x, a, b).1.distance(x) - roads.segment(k).corridor_half_width()
            });
            past[0].min(past[1])
        };
        let n = (p.distance(q) / 0.5).ceil() as usize;
        if (1..n).all(|k| off(p.lerp(q, k as f32 / n as f32)) <= OFF_PAVING) {
            return None;
        }
        // Both back toward the junction along their own street.
        let (d, e) = (roads.away_dir(s, nid), roads.away_dir(u, nid));
        let across = d.perp_dot(e);
        if across.abs() < 0.2 {
            return None;
        }
        let at = p + d * ((q - p).perp_dot(e) / across);
        ((at - p).dot(d) < 0.0 && (at - q).dot(e) < 0.0).then_some(at)
    }

    /// Pair each end of the first segment in `among` with the nearest end
    /// of the other; false when there is no other.
    pub(super) fn pair_ends(&mut self, among: &[End]) -> bool {
        let Some(first) = among.first() else { return false };
        let first_seg = first.1;
        let (mine, theirs): (Vec<End>, Vec<End>) = among.iter().partition(|x| x.1 == first_seg);
        for (na, _, _) in mine {
            let p = self.nodes[na as usize].pos;
            if let Some((nb, _, _)) = theirs.iter().copied().min_by(|x, y| self.nodes[x.0 as usize].pos.distance(p).total_cmp(&self.nodes[y.0 as usize].pos.distance(p))) {
                self.link(na, nb, false);
            }
        }
        !theirs.is_empty()
    }

    pub(super) fn hub(&mut self, at: Vec2, e: &[End]) {
        let hub = self.add_node(at, None);
        for (n, _, _) in e {
            self.link(*n, hub, false);
        }
    }

    /// [ped-highway] `hub`, except at a road node on a highway or slip road
    /// carriageway (a footpath dropped onto a ramp): no node out on the
    /// carriageway; the ends there are joined to each other directly, and
    /// a lone end is left a dead end short of it.
    pub(super) fn hub_off_carriageway(&mut self, roads: &RoadNetwork, nid: NodeId, at: Vec2, e: &[End]) {
        let carriageway = roads.node(nid).segments.iter().any(|&s| {
            let sg = roads.segment(s);
            sg.alive && sg.is_motorway() && !sg.tunnel
        });
        if !carriageway {
            self.hub(at, e);
            return;
        }
        if let Some((first, rest)) = e.split_first() {
            for x in rest {
                self.link(first.0, x.0, false);
            }
        }
    }

    /// `zebras`: the mid-block crosswalks (street, where along it), the
    /// player's (`placed_crossings`).
    pub fn build(roads: &RoadNetwork, lots: &SlotMap<LotId, Lot>, land_value: &LandValue, version: u64, zebras_at: &[(SegmentId, f32)]) -> Self {
        let mut g = WalkGraph { version, ..Default::default() };

        #[cfg(feature = "profile")]
        let mut _ph = crate::prof::Guard::new("wb.streets");
        // ── streets and paths ────────────────────────────────────────────
        // Endpoints per road node: (node index, segment, side).
        let mut ends: Vec<Vec<End>> = vec![Vec::new(); roads.nodes.len()];
        let mut street_nodes: Vec<u32> = Vec::new();
        // Pavement node opposite every lot front, keyed by lot.
        let mut front_nodes: HashMap<LotId, u32> = HashMap::new();
        // Usable lots by the segment they front, in lot order, so each
        // segment looks only at its own lots.
        let mut fronting: HashMap<SegmentId, Vec<(LotId, &Lot)>> = HashMap::new();
        for (id, l) in lots.iter() {
            if !l.landlocked {
                fronting.entry(l.front_segment).or_default().push((id, l));
            }
        }
        let mut zebras: HashMap<SegmentId, Vec<f32>> = HashMap::new();
        // [r10-walk-kerb] Each street's pavement nodes per side, in order
        // along it, for footpath ends left at its kerb (`join_kerb_ends`).
        let mut pavements: HashMap<SegmentId, [Vec<u32>; 2]> = HashMap::new();
        for &(s, t) in zebras_at {
            zebras.entry(s).or_default().push(t);
        }
        // [r47-cross] Where the crosswalks of the junctions lie: by the piece of street and its
        // end toward the junction, which junction's, over which of its arms, and how far in.
        // The pieces of a curve before them have no sidewalks of their own: the corner's go
        // along them (`along_the_corner`).
        let mut mouths: HashMap<(SegmentId, NodeId), (NodeId, SegmentId, f32)> = HashMap::new();
        let mut inside: std::collections::HashSet<SegmentId> = Default::default();
        for n in (0..roads.nodes.len() as u32).map(NodeId).filter(|&n| is_junction(roads, n)) {
            for arm in roads.streets_at(n).filter(|&s| roads.segment(s).walkable()) {
                let place = crosswalk_place(roads, n, arm);
                mouths.insert((place.on, place.near), (n, arm, place.back));
                inside.extend(roads.pieces_from(n, arm).map(|p| p.seg).take_while(|&s| s != place.on));
            }
        }
        // A footpath meeting streets ends on their pavement.
        let path_setback = |n: NodeId| if roads.street_degree(n) > 0 { widest(roads, n) + BESIDE_CURB } else { 0.0 };
        for (sid, seg) in roads.alive_segments() {
            // No one walks along a highway or its slip roads (hard
            // shoulders, not pavements), nor in a car-only tunnel.
            // [walk-networks] A pedestrian tunnel, or a street tunnel set to
            // Mixed, is walked: Harvey's east district was joined to the
            // town only by one, and was an island on foot.
            if !seg.walkable() || inside.contains(&sid) {
                continue;
            }
            let first_node = g.nodes.len();
            let (a, b) = roads.segment_points(sid);
            let len = a.distance(b).max(1e-3);
            let d = (b - a) / len;
            let right = Vec2::new(-d.y, d.x);
            let fronts = fronting.get(&sid).map(Vec::as_slice).unwrap_or(&[]);
            match seg.kind {
                RoadKind::Street => {
                    let off = seg.half_width() + BESIDE_CURB;
                    let mouth = [seg.a, seg.b].map(|n| mouths.get(&(sid, n)).copied());
                    let taken: f32 = mouth.iter().flatten().map(|m| m.2).sum();
                    let mids: Vec<f32> = zebras.get(&sid).cloned().unwrap_or_default();
                    // (Its ends no farther in than the first and the last of those.)
                    let [first, last] = [mids.iter().copied().fold(1.0, f32::min), 1.0 - mids.iter().copied().fold(0.0, f32::max)].map(|t| (t * len - 0.2).max(0.0));
                    let mut zebra_nodes: Vec<[u32; 2]> = vec![[0; 2]; mids.len()];
                    let mut lot_nodes: [Vec<(f32, u32)>; 2] = [Vec::new(), Vec::new()];
                    let mut lines: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
                    for (si, side) in [-1i8, 1].into_iter().enumerate() {
                        let o = right * off * side as f32;
                        // How far in from the street's ends this sidewalk ends: at a junction's
                        // crosswalk; where the street goes on, where it meets the next one's
                        // (`joint_in`), as far as there is room for it; at the end elsewhere.
                        let joints = [0, 1].map(|k| if mouth[k].is_some() { 0.0 } else { joint_in(roads, [seg.a, seg.b][k], sid, o) });
                        let room = ((len * 0.8 - taken).max(0.0) / joints.map(|x| x.max(0.0)).iter().sum::<f32>().max(1e-3)).min(1.0);
                        let [sa, sb] = [0, 1].map(|k| mouth[k].map_or((joints[k] * if joints[k] > 0.0 { room } else { 1.0 }).min([first, last][k]), |m| m.2));
                        let (ta, tb) = (sa.max(0.0) / len + 0.01, 1.0 - sb.max(0.0) / len - 0.01);
                        let (ta, tb) = (ta.min(tb), tb.max(ta));
                        // Lots fronting this side, and the zebras, ordered along the segment.
                        let mut stops: Vec<(f32, Stop)> = fronts
                            .iter()
                            .filter(|(_, l)| ((l.entrance() - a).dot(right) >= 0.0) == (side > 0))
                            .map(|(id, l)| (l.front_t.clamp(0.02, 0.98).clamp(ta, tb), Stop::Lot(*id)))
                            .collect();
                        stops.extend(mids.iter().enumerate().map(|(k, &t)| (t, Stop::Zebra(k))));
                        stops.sort_by(|x, y| x.0.total_cmp(&y.0));
                        let na = g.add_node(a + d * sa + o, None);
                        let mut prev = na;
                        lines[si].push(na);
                        for (t, stop) in stops {
                            let n = g.add_node(a + d * (t * len) + o, None);
                            lines[si].push(n);
                            match stop {
                                Stop::Lot(lid) => {
                                    g.nodes[n as usize].near.push(lid);
                                    front_nodes.insert(lid, n);
                                    lot_nodes[si].push((t, n));
                                }
                                Stop::Zebra(k) => zebra_nodes[k][si] = n,
                            }
                            g.link(prev, n, false);
                            street_nodes.push(n);
                            prev = n;
                        }
                        let nb = g.add_node(b - d * sb + o, None);
                        g.link(prev, nb, false);
                        lines[si].push(nb);
                        for (k, (n, at)) in [(seg.a, na), (seg.b, nb)].into_iter().enumerate() {
                            let (n, arm) = mouth[k].map_or((n, sid), |m| (m.0, m.1));
                            ends[n.0 as usize].push((at, arm, side));
                        }
                        street_nodes.push(na);
                        street_nodes.push(nb);
                    }
                    pavements.insert(sid, lines);
                    for z in zebra_nodes {
                        g.link_cross(z[0], z[1], sid, None, CrossingKind::Zebra, roads);
                    }
                    // Jaywalkers' short cuts: straight over to the lot
                    // front opposite.
                    if !seg.fronts_nothing() {
                        for &(t, n) in &lot_nodes[0] {
                            let best = lot_nodes[1].iter().min_by(|x, y| (x.0 - t).abs().total_cmp(&(y.0 - t).abs()));
                            if let Some(&(_, n2)) = best.filter(|x| (x.0 - t).abs() * len <= JAY_REACH) {
                                g.link_cross(n, n2, sid, None, CrossingKind::Jay, roads);
                            }
                        }
                    }
                }
                RoadKind::Rail => {}
                RoadKind::Path => {
                    // Homes may line a path: a node opposite each of them.
                    let (sa, sb) = (path_setback(seg.a).min(len * 0.4), path_setback(seg.b).min(len * 0.4));
                    let mut stops: Vec<(f32, LotId)> = fronts.iter().map(|(id, l)| (l.front_t.clamp(0.02, 0.98), *id)).collect();
                    stops.sort_by(|x, y| x.0.total_cmp(&y.0));
                    let na = g.add_node(a + d * sa, None);
                    let mut prev = na;
                    for (t, lid) in stops {
                        let n = g.add_node(a + d * (t * len), None);
                        g.nodes[n as usize].near.push(lid);
                        g.link(prev, n, false);
                        front_nodes.insert(lid, n);
                        street_nodes.push(n);
                        prev = n;
                    }
                    let nb = g.add_node(b - d * sb, None);
                    g.link(prev, nb, false);
                    ends[seg.a.0 as usize].push((na, sid, 0));
                    ends[seg.b.0 as usize].push((nb, sid, 0));
                    street_nodes.push(na);
                    street_nodes.push(nb);
                }
            }
            // [walk-networks] Down in a tunnel: its walkway nodes stand at
            // the bore's depth (negative `level`), so nobody on the street
            // above is snapped onto them, no lot's front joins them, and a
            // walker there is drawn underground (`World::walker_way_height`).
            if seg.tunnel {
                street_nodes.retain(|&n| (n as usize) < first_node);
                let (la, lb) = (roads.node(seg.a).level, roads.node(seg.b).level);
                for n in &mut g.nodes[first_node..] {
                    let t = geom::project_on_segment(n.pos, a, b).0;
                    n.level = (la + (lb - la) * t).min(-0.5);
                }
            }
            // [r4-metroloop] Up on a viaduct or a raised bridge: its
            // pavements are marked as a deck, so a walk from the ground
            // beside it (a metro platform under Harvey's Kessler Drive
            // viaduct) is not snapped up onto it.
            let (la, lb) = (roads.node(seg.a).level, roads.node(seg.b).level);
            if !seg.tunnel {
                let right = (b - a).perp();
                for n in &mut g.nodes[first_node..] {
                    n.on = Some((sid, geom::project_on_segment(n.pos, a, b).0));
                    n.side = seg.is_street().then(|| if (n.pos - a).dot(right) > 0.0 { Hand::Right } else { Hand::Left });
                }
            }
            if !seg.tunnel && (seg.bridge || seg.viaduct || la.abs() > 0.3 || lb.abs() > 0.3) {
                for n in &mut g.nodes[first_node..] {
                    n.lifted = true;
                }
            }
            if !seg.tunnel && la.max(lb) >= crate::roads::VIADUCT_LEVEL {
                for n in &mut g.nodes[first_node..] {
                    let t = geom::project_on_segment(n.pos, a, b).0;
                    n.deck = la + (lb - la) * t >= crate::roads::VIADUCT_LEVEL;
                }
                let side = if seg.is_street() { crate::zoning::SIDEWALK } else { 0.0 };
                g.decks.push((a, b, la, lb, seg.half_width() + side + 0.5));
            }
        }
        // Joins at road nodes: plain bends link matching sides directly;
        // junctions get crosswalks and corners; a footpath meeting a street
        // gets a zebra; a dead end is crossed at its end.
        // [walk-networks] (first node added, road node) per road node, to
        // put the hubs and corners of a junction down in a tunnel at its
        // depth afterwards.
        let mut added_at: Vec<(usize, usize)> = Vec::new();
        for (ni, node) in roads.nodes.iter().enumerate() {
            let e = &ends[ni];
            if e.is_empty() {
                continue;
            }
            added_at.push((g.nodes.len(), ni));
            let nid = NodeId(ni as u32);
            let mut streets: Vec<SegmentId> = Vec::new();
            let mut paths = 0;
            let mut arms: Vec<SegmentId> = Vec::new();
            for x in e {
                if !arms.contains(&x.1) {
                    arms.push(x.1);
                    if roads.segment(x.1).is_street() {
                        streets.push(x.1);
                    } else {
                        paths += 1;
                    }
                }
            }
            // A junction of three or more streets, slip roads counted (the
            // crosswalks are painted where the kerbs meet them all).
            if !streets.is_empty() && is_junction(roads, nid) {
                let first = g.nodes.len() as u32;
                g.junction(roads, nid, node.pos, e);
                // (Whoever lives along the curve comes out onto the corner's sidewalk.)
                if streets.iter().any(|&s| inside.contains(&s)) {
                    street_nodes.extend(first..g.nodes.len() as u32);
                }
                continue;
            }
            if streets.is_empty() || (arms.len() == 2 && streets.len() == 2) || (arms.len() == 1 && paths == 1) {
                // Footpaths only, or a plain bend of two streets.
                if arms.len() == 2 && e.len() >= 2 {
                    if !g.pair_ends(e) {
                        g.hub_off_carriageway(roads, nid, node.pos, e);
                    }
                } else {
                    g.hub_off_carriageway(roads, nid, node.pos, e);
                }
                continue;
            }
            // One or two streets with footpaths, or a dead end.
            let on_street: Vec<End> = e.iter().copied().filter(|x| roads.segment(x.1).is_street()).collect();
            if streets.len() == 2 {
                g.pair_ends(&on_street);
            }
            let s0 = streets[0];
            let sides: Vec<u32> = on_street.iter().filter(|x| x.1 == s0).map(|x| x.0).collect();
            let mut joins: Vec<u32> = on_street.iter().map(|x| x.0).collect();
            let on_ring = roads.ring_of_segment(s0).is_some();
            if roads.street_degree(nid) > streets.len() {
                // [r47-cross] It goes on as a road for cars only: its sidewalks end there. (People
                // walked around its end, across eight lanes.)
            } else if sides.len() == 2 && roads.segment(s0).walkable() && streets.len() == 1 && !on_ring {
                // [r1-roads] (K47, K48) A dead end: the pavement runs on
                // round its end (where `nd_procgen::street::cul_de_sac`
                // paves it), so walkers go round instead of standing in
                // the turning head waiting for a gap (it used to be an
                // unmarked crossing over the end: people waited there for
                // ever behind lorries stuck in it).
                let away = roads.away_dir(s0, nid);
                let right = Vec2::new(-away.y, away.x);
                let off = roads.segment(s0).half_width() + BESIDE_CURB;
                let cap = node.pos - away * BESIDE_CURB;
                let corners = [g.add_node(cap + right * off, None), g.add_node(cap - right * off, None)];
                g.link(corners[0], corners[1], false);
                for &sd in &sides {
                    let p = g.nodes[sd as usize].pos;
                    let near = if g.nodes[corners[0] as usize].pos.distance(p) <= g.nodes[corners[1] as usize].pos.distance(p) { corners[0] } else { corners[1] };
                    g.link(sd, near, false);
                }
                joins.extend(corners);
            } else if sides.len() == 2 && roads.segment(s0).walkable() {
                // [walk-crossings] A path meeting a roundabout's ring: no
                // zebra over the ring (drivers there give way to nobody;
                // G20), only an unmarked way over to the island.
                let kind = if streets.len() == 2 && paths > 0 && !on_ring { CrossingKind::Zebra } else { CrossingKind::Informal };
                g.link_cross(sides[0], sides[1], s0, Some(nid), kind, roads);
                if let Some(c) = g.crossings.last_mut() {
                    c.ring = on_ring;
                }
            }
            for x in e.iter().filter(|x| !roads.segment(x.1).is_street()) {
                let p = g.nodes[x.0 as usize].pos;
                if let Some(best) = joins.iter().copied().min_by(|&u, &v| g.nodes[u as usize].pos.distance(p).total_cmp(&g.nodes[v as usize].pos.distance(p))) {
                    g.link(x.0, best, false);
                }
            }
        }

        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.levels"); };
        let joins_end = g.nodes.len();
        for (k, &(from, ni)) in added_at.iter().enumerate() {
            let to = added_at.get(k + 1).map_or(joins_end, |x| x.0);
            let rn = &roads.nodes[ni];
            let underground = rn.level <= crate::roads::TUNNEL_LEVEL && rn.segments.iter().all(|&s| {
                let sg = roads.segment(s);
                !sg.alive || !sg.walkable() || sg.tunnel
            });
            if underground {
                for n in &mut g.nodes[from..to] {
                    n.level = rn.level.min(-0.5);
                }
            }
            if !underground {
                for n in g.nodes[from..to].iter_mut().filter(|n| n.on.is_none()) {
                    n.on = arm_beside(roads, NodeId(ni as u32), n.pos);
                }
            }
            // [r4-metroloop] A junction up on a viaduct: its corners too.
            if !underground && rn.level.abs() > 0.3 {
                for n in &mut g.nodes[from..to] {
                    n.lifted = true;
                    n.deck = rn.level >= crate::roads::VIADUCT_LEVEL;
                }
            }
        }

        // [r10-walk-kerb] A footpath end left at a street's kerb with no road
        // node there joins the pavement (saves from before paths reached a
        // wide street's pavement, `RoadNetwork::end_target`).
        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.kerb"); };
        g.join_kerb_ends(roads, &ends, &mut pavements);

        g.close_redundant_path_zebras(roads);

        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.lots"); };
        // ── lots ─────────────────────────────────────────────────────────
        // Each usable lot gets a loop inset from its edges with a node at
        // every vertex and every edge midpoint; the front midpoint links to
        // the nearest street node.
        let street_grid = Grid::new(NODE_CELL, street_nodes.iter().map(|&n| (g.nodes[n as usize].pos, g.nodes[n as usize].pos)));
        struct LoopInfo {
            lot: LotId,
            /// Node at each edge midpoint, by edge index.
            mids: Vec<u32>,
            through: bool,
            /// [r45-crowd] A beach's corners by its steps down from the
            /// street: joined to their foot, not to the top.
            by_steps: Option<[u32; 2]>,
        }
        let mut loops: Vec<LoopInfo> = Vec::new();
        for (lid, lot) in lots.iter() {
            if lot.polygon.len() < 3 {
                continue;
            }
            let ring = crate::prof!("wb.inset", geom::inset_ring(&lot.polygon, LOOP_INSET));
            if ring.len() != lot.polygon.len() {
                continue;
            }
            let n = ring.len();
            let verts: Vec<u32> = ring.iter().map(|p| g.add_node(*p, Some(lid))).collect();
            let mut mids = Vec::with_capacity(n);
            // The front edge, whose midpoint goes to the sidewalk.
            let front_i = (0..n)
                .min_by(|&a, &b| {
                    let ma = (lot.polygon[a] + lot.polygon[(a + 1) % n]) * 0.5;
                    let mb = (lot.polygon[b] + lot.polygon[(b + 1) % n]) * 0.5;
                    ma.distance(lot.entrance()).total_cmp(&mb.distance(lot.entrance()))
                })
                .unwrap_or(0);
            let by_steps = (lot.shore.beach && lot.park.is_some()).then(|| [verts[front_i], verts[(front_i + 1) % n]]);
            for i in 0..n {
                let m = g.add_node(ring[i].lerp(ring[(i + 1) % n], 0.5), Some(lid));
                if i != front_i || by_steps.is_none() {
                    g.link(verts[i], m, true);
                    g.link(m, verts[(i + 1) % n], true);
                }
                mids.push(m);
            }
            let front = mids[front_i];
            let fp = g.nodes[front as usize].pos;
            match front_nodes.get(&lid) {
                // [r45-crowd] A beach by a junction, whose sidewalk has its
                // place further along: along it to the top of the steps, not
                // aslant over the wall beside them.
                Some(&n) if by_steps.is_some() && {
                    let (door, inward, _) = crate::shore::beach_door(lot);
                    (g.nodes[n as usize].pos - door).perp_dot(inward).abs() > super::BEACH_STEPS_HALF
                } => {
                    let (door, inward, _) = crate::shore::beach_door(lot);
                    let top = g.add_node(door - inward, Some(lid));
                    g.nodes[top as usize].on = way_beside(roads, g.nodes[n as usize].on, door - inward);
                    g.link(front, top, true);
                    g.link(top, n, true);
                }
                Some(&n) => g.link(front, n, true),
                None => {
                    // Items are positions in `street_nodes`, so a tie goes
                    // to the earlier entry as a scan would resolve it.
                    let within = |i: u32| {
                        let d = g.nodes[street_nodes[i as usize] as usize].pos.distance(fp);
                        if d < FRONT_REACH { d } else { f32::INFINITY }
                    };
                    if let Some((i, _)) = street_grid.nearest_within(fp, FRONT_REACH, within) {
                        let best = street_nodes[i as usize];
                        g.link(front, best, true);
                        g.nodes[best as usize].near.push(lid);
                    }
                }
            }
            // The Stacks get an alley cross through the middle, and so does
            // unusable ground: it is open land people cross freely.
            if lot.landlocked || (lot.land_use == LandUse::Residential && Tier::for_land_value(land_value.at(lot.center)) == Tier::Low) {
                let c = g.add_node(lot.center, Some(lid));
                let mut picks: Vec<(f32, u32)> = mids.iter().map(|&m| (g.nodes[m as usize].pos.distance(lot.center), m)).collect();
                picks.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_, m) in picks.into_iter().take(4) {
                    g.link(c, m, true);
                }
            }
            loops.push(LoopInfo { lot: lid, mids, through: walkable_through(lot, land_value), by_steps });
        }

        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.gates"); };
        // ── gates between neighbouring lots ──────────────────────────────
        // Edges that run along each other for a few metres get a gate at the
        // shared stretch, linking the two loops' midpoint nodes.
        let mut grid: HashMap<(i32, i32), Vec<(usize, usize)>> = HashMap::new();
        let cell = 12.0;
        for (li, info) in loops.iter().enumerate() {
            let poly = &lots[info.lot].polygon;
            let n = poly.len();
            for i in 0..n {
                let m = (poly[i] + poly[(i + 1) % n]) * 0.5;
                grid.entry(((m.x / cell).floor() as i32, (m.y / cell).floor() as i32)).or_default().push((li, i));
            }
        }
        let mut gated: Vec<(u32, u32)> = Vec::new();
        for (li, info) in loops.iter().enumerate() {
            if !info.through {
                continue;
            }
            let poly = &lots[info.lot].polygon;
            let n = poly.len();
            for i in 0..n {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let m = (a + b) * 0.5;
                let cx = (m.x / cell).floor() as i32;
                let cy = (m.y / cell).floor() as i32;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let Some(list) = grid.get(&(cx + dx, cy + dy)) else { continue };
                        for &(lj, j) in list {
                            if lj <= li || !loops[lj].through {
                                continue;
                            }
                            // [waterfront] A public beach opens only onto a park.
                            if !beach_gate_ok(&lots[info.lot], &lots[loops[lj].lot]) {
                                continue;
                            }
                            let other = &lots[loops[lj].lot].polygon;
                            let (c, d) = (other[j], other[(j + 1) % other.len()]);
                            if let Some((lo, hi)) = geom::shared_stretch(a, b, c, d) {
                                if hi - lo >= GATE_MIN_SHARED {
                                    let na = info.mids[i];
                                    let nb = loops[lj].mids[j];
                                    if !gated.contains(&(na, nb)) {
                                        gated.push((na, nb));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for (a, b) in gated {
            g.link(a, b, true);
        }
        // [pt-walk] A landlocked lot whose front is out of reach of the
        // pavement and whose neighbours give it no gate (industry) was an
        // island in the walk graph: its workers could not walk in (a
        // battery plant behind a factory). It gets a way out to the nearest
        // pavement, as its car has a drive. Not a public beach: one behind
        // private lots is meant to have no way on (`beach_gate_ok`).
        // [r10-walk-kerb] Landlocked lots gated only to each other are one
        // island too (nine little walk networks of empty back lots in
        // Harvey's day-80 city, each pair joined by a gate and to nothing
        // else): the group gets one way out, from the lot nearest a pavement.
        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.landlocked"); };
        let landlocked: Vec<usize> = (0..loops.len()).filter(|&k| lots[loops[k].lot].landlocked && !lots[loops[k].lot].shore.beach).collect();
        let member: HashMap<LotId, usize> = landlocked.iter().enumerate().map(|(i, &k)| (loops[k].lot, i)).collect();
        let mut group: Vec<usize> = (0..landlocked.len()).collect();
        fn root(group: &mut [usize], mut x: usize) -> usize {
            while group[x] != x {
                group[x] = group[group[x]];
                x = group[x];
            }
            x
        }
        // Whether a group has a way out: an edge to a pavement, a path, or a
        // lot that is not landlocked.
        let mut out = vec![false; landlocked.len()];
        for (i, &k) in landlocked.iter().enumerate() {
            let own = loops[k].lot;
            for &m in &loops[k].mids {
                for e in &g.adj[m as usize] {
                    match g.nodes[e.to as usize].lot {
                        Some(l) if l == own => {}
                        Some(l) if member.contains_key(&l) => {
                            let (a, b) = (root(&mut group, i), root(&mut group, member[&l]));
                            if a != b {
                                group[a.max(b)] = a.min(b);
                            }
                        }
                        _ => out[i] = true,
                    }
                }
            }
        }
        for i in 0..landlocked.len() {
            let r = root(&mut group, i);
            out[r] |= out[i];
        }
        // Each group without a way out: its lot's edge midpoint nearest a
        // pavement node (the first lot's on a tie), joined to that node.
        let street_dist = |p: Vec2| street_grid.nearest(p, |i| g.nodes[street_nodes[i as usize] as usize].pos.distance(p)).map_or(f32::INFINITY, |x| x.1);
        let mut exits: std::collections::BTreeMap<usize, (f32, u32, LotId)> = Default::default();
        for (i, &k) in landlocked.iter().enumerate() {
            let r = root(&mut group, i);
            if out[r] {
                continue;
            }
            for &m in &loops[k].mids {
                let d = street_dist(g.nodes[m as usize].pos);
                if exits.get(&r).is_none_or(|x| d < x.0) {
                    exits.insert(r, (d, m, loops[k].lot));
                }
            }
        }
        for (_, (_, front, lot)) in exits {
            let fp = g.nodes[front as usize].pos;
            let within = |i: u32| {
                let d = g.nodes[street_nodes[i as usize] as usize].pos.distance(fp);
                if d < LANDLOCKED_REACH { d } else { f32::INFINITY }
            };
            if let Some((i, _)) = street_grid.nearest_within(fp, LANDLOCKED_REACH, within) {
                let best = street_nodes[i as usize];
                g.link(front, best, true);
                g.nodes[best as usize].near.push(lot);
            }
        }

        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.parks"); };
        // ── parks ────────────────────────────────────────────────────────
        // Park paths are public: every path vertex is a node, each path's
        // first point (an entrance) joins the lot loop, and benches hang
        // off the nearest path node so people can walk to them and sit.
        let loop_mids: HashMap<LotId, Vec<u32>> = loops.iter().map(|l| (l.lot, l.mids.clone())).collect();
        let by_steps: HashMap<LotId, [u32; 2]> = loops.iter().filter_map(|l| Some((l.lot, l.by_steps?))).collect();
        // [K10] Each grounds' ways in, to join those of grounds beside it.
        let mut gates_in: Vec<(LotId, u32)> = Vec::new();
        for (lid, lot) in lots.iter() {
            let Some(park) = &lot.park else { continue };
            let mut path_nodes: Vec<u32> = Vec::new();
            for path in &park.paths {
                let mut prev: Option<u32> = None;
                for p in path {
                    // Reuse a node already at this spot (the hub is shared).
                    let n = match path_nodes.iter().copied().find(|&n| g.nodes[n as usize].pos.distance(*p) < 0.3) {
                        Some(n) => n,
                        None => {
                            let n = g.add_node(*p, Some(lid));
                            path_nodes.push(n);
                            n
                        }
                    };
                    if let Some(pv) = prev {
                        g.link_kind(pv, n, true, true);
                    }
                    prev = Some(n);
                }
                if let (Some(&first), Some(mids)) = (path.first(), loop_mids.get(&lid)) {
                    let entrance = path_nodes.iter().copied().find(|&n| g.nodes[n as usize].pos.distance(first) < 0.3);
                    let nearest = mids.iter().copied().min_by(|&a, &b| g.nodes[a as usize].pos.distance(first).total_cmp(&g.nodes[b as usize].pos.distance(first)));
                    if let (Some(e), Some(m)) = (entrance, nearest) {
                        g.link_kind(e, m, true, true);
                    }
                    if let Some(e) = entrance.filter(|_| park.entrances.iter().any(|x| x.distance(first) < 0.3)) {
                        gates_in.push((lid, e));
                    }
                }
            }
            // [r45-crowd] Nobody gets on or off a beach's steps half way:
            // its corners and its towels are reached from their foot on.
            let below = &path_nodes[(lot.shore.beach && path_nodes.len() > 1) as usize..];
            for &corner in by_steps.get(&lid).into_iter().flatten() {
                if let Some(&foot) = below.first() {
                    g.link_kind(corner, foot, true, true);
                }
            }
            for (pos, facing) in &park.benches {
                let n = g.add_node(*pos, Some(lid));
                if let Some(&near) = below.iter().min_by(|&&a, &&b| g.nodes[a as usize].pos.distance(*pos).total_cmp(&g.nodes[b as usize].pos.distance(*pos))) {
                    g.link_kind(n, near, true, true);
                }
                g.benches.push((n, lid, *facing));
            }
        }
        // [K10] Two grounds side by side (a zoo by a botanical garden, a
        // park) whose walks both come out to the seam between them
        // (`World::join_neighbouring_grounds`) are joined there.
        for (i, &(la, a)) in gates_in.iter().enumerate() {
            for &(lb, b) in &gates_in[i + 1..] {
                if la == lb {
                    continue;
                }
                let (pa, pb) = (g.nodes[a as usize].pos, g.nodes[b as usize].pos);
                if pa.distance(pb) > SEAM_GATE_REACH {
                    continue;
                }
                let mid = (pa + pb) * 0.5;
                let on_seam = [la, lb].iter().all(|l| geom::distance_to_outline(mid, &lots[*l].polygon) < 3.0);
                if on_seam && !g.adj[a as usize].iter().any(|e| e.to == b) {
                    g.link_kind(a, b, true, true);
                }
            }
        }
        for (k, b) in g.benches.iter().enumerate() {
            g.bench_lots.entry(b.1).or_default().push(k as u32);
        }
        #[cfg(feature = "profile")]
        { _ph = crate::prof::Guard::new("wb.reindex"); };
        g.reindex();
        g
    }

    /// [r10-walk-kerb] Join each footpath end that meets no street at its
    /// road node but lies by a street's pavement (`KERB_JOIN_REACH` from
    /// its middle, at about the street's level, not a highway's or a
    /// car-only road's, no track between) to that pavement: to a node of it
    /// within `KERB_NODE_SNAP` (a lot front, a zebra's end), else to a node
    /// put on the pavement there. Harvey's Umbra Terrace (flag day 80: 25
    /// buildings, 114 residents) was walled off behind two paths that
    /// stopped on Kessler Avenue's kerb, joined to nothing. The nearest
    /// pavement wins (ties to the lower street id), so the graph is the same
    /// on every build. `pavements` are the streets' pavement nodes per side
    /// in order along them; a node put on one is added to its line.
    pub(super) fn join_kerb_ends(&mut self, roads: &RoadNetwork, ends: &[Vec<End>], pavements: &mut HashMap<SegmentId, [Vec<u32>; 2]>) {
        // Nearest point of a line of nodes: (distance, edge index, point).
        fn nearest_on(g: &WalkGraph, line: &[u32], p: Vec2) -> Option<(f32, usize, Vec2)> {
            line.windows(2)
                .enumerate()
                .map(|(k, w)| {
                    let q = geom::project_on_segment(p, g.nodes[w[0] as usize].pos, g.nodes[w[1] as usize].pos).1;
                    (q.distance(p), k, q)
                })
                .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
        }
        for (ni, e) in ends.iter().enumerate() {
            let Some(&(end, _, _)) = e.first() else { continue };
            let nid = NodeId(ni as u32);
            let node = roads.node(nid);
            // Footpaths alone at this node (one meeting a street is joined
            // to its pavement there already).
            if node.segments.iter().any(|&s| roads.segment(s).alive && roads.segment(s).kind != RoadKind::Path) {
                continue;
            }
            let p = node.pos;
            let mut near = roads.segments_near(p, crate::roads::PAVEMENT_REACH_MAX);
            near.sort();
            // (distance to the pavement, street, side)
            let mut best: Option<(f32, SegmentId, usize)> = None;
            for sid in near {
                let sg = roads.segment(sid);
                if !sg.is_street() || !sg.walkable() || sg.tunnel {
                    continue;
                }
                let Some(lines) = pavements.get(&sid) else { continue };
                let (a, b) = roads.segment_points(sid);
                let (t, q) = geom::project_on_segment(p, a, b);
                if (roads.segment_level(sid, t) - node.level).abs() >= crate::roads::GRADE_SEPARATION {
                    continue;
                }
                // The pavement on the end's side (side -1 first, as laid).
                let d = (b - a).normalize_or_zero();
                let si = if (p - q).dot(Vec2::new(-d.y, d.x)) >= 0.0 { 1 } else { 0 };
                let Some((dist, _, at)) = nearest_on(self, &lines[si], p) else { continue };
                if dist > KERB_JOIN_REACH || best.is_some_and(|x| x.0 <= dist) {
                    continue;
                }
                // Never over track (a line laid between the path and the street).
                let over_track = roads.segments_near(p, KERB_JOIN_REACH + 1.0).into_iter().any(|r| {
                    let rs = roads.segment(r);
                    rs.is_rail() && {
                        let (ra, rb) = roads.segment_points(r);
                        geom::segments_cross(p, at, ra, rb)
                    }
                });
                if !over_track {
                    best = Some((dist, sid, si));
                }
            }
            let Some((_, sid, si)) = best else { continue };
            let line = &pavements[&sid][si];
            let Some((_, k, at)) = nearest_on(self, line, p) else { continue };
            let (u, v) = (line[k], line[k + 1]);
            let target = if self.nodes[u as usize].pos.distance(at) <= KERB_NODE_SNAP {
                u
            } else if self.nodes[v as usize].pos.distance(at) <= KERB_NODE_SNAP {
                v
            } else {
                let n = self.split_pavement(u, v, at);
                if let Some(lines) = pavements.get_mut(&sid) {
                    lines[si].insert(k + 1, n);
                }
                n
            };
            self.link(end, target, false);
        }
    }

    /// [r10-walk-kerb] Put a node on the pavement edge `u`-`v` at `at`
    /// (standing as `u` does: its level, on a deck or not).
    fn split_pavement(&mut self, u: u32, v: u32, at: Vec2) -> u32 {
        let n = self.add_node(at, None);
        let (level, deck, lifted, on, side) = {
            let (x, y) = (&self.nodes[u as usize], &self.nodes[v as usize]);
            let on = match (x.on, y.on) {
                (Some((s, t)), Some((r, q))) if s == r => Some((s, t + (q - t) * geom::project_on_segment(at, x.pos, y.pos).0)),
                _ => x.on,
            };
            (x.level, x.deck, x.lifted, on, x.side.filter(|_| x.side == y.side))
        };
        let m = &mut self.nodes[n as usize];
        m.level = level;
        m.deck = deck;
        m.lifted = lifted;
        m.on = on;
        m.side = side;
        self.adj[u as usize].retain(|e| !(e.to == v && e.cross == NO_CROSSING));
        self.adj[v as usize].retain(|e| !(e.to == u && e.cross == NO_CROSSING));
        self.link(u, n, false);
        self.link(n, v, false);
        n
    }

    /// [r1-roads] (K15) A footpath meeting a street a few metres from a
    /// crosswalk already there (a junction's, or another zebra) gets no
    /// zebra of its own: the path ends on the pavement and walkers cross
    /// at the crosswalk beside it (a second zebra a few metres from the
    /// junction's stopped the traffic twice). Its crossing is closed, so
    /// nothing is painted there (`World::closed_crosswalks`). The footbridge
    /// case is `apply_upgrades`' (`FOOTBRIDGE_REPLACES`).
    pub(super) fn close_redundant_path_zebras(&mut self, roads: &RoadNetwork) {
        let dir_of = |c: &Crossing| {
            let (s0, s1) = roads.segment_points(c.segment);
            (s1 - s0).normalize_or_zero()
        };
        let mut close: Vec<u32> = Vec::new();
        for (k, c) in self.crossings.iter().enumerate() {
            // (K48) A junction's crosswalk over a short dead-end stub: the
            // pavement runs round the stub's end a few metres off, so the
            // walkers go round it (Willow Broadway, a 19 m stub off Zenith
            // Circus, had a crosswalk over its mouth beside its end).
            if c.kind == CrossingKind::Junction && !c.closed {
                if let Some(end) = c.node.and_then(|n| roads.pieces_from(n, c.arm).take_while(|p| p.start < DEAD_END_STUB).last()) {
                    let lone = roads.node(end.far).segments.iter().filter(|&&o| roads.try_segment(o).is_some()).count() == 1;
                    if lone && end.start + end.len <= DEAD_END_STUB {
                        close.push(k as u32);
                        continue;
                    }
                }
            }
            // [r4-crossings] Over a roundabout's ring a crossing is the
            // unmarked way over to its island; it counts here like a zebra.
            let proper = |o: &Crossing| matches!(o.kind, CrossingKind::Junction | CrossingKind::Zebra) || (o.kind == CrossingKind::Informal && o.ring);
            if c.closed || !proper(c) {
                continue;
            }
            let d = dir_of(c);
            let beside = |j: usize, o: &Crossing, reach: f32| {
                j != k && !o.closed && !close.contains(&(j as u32)) && proper(o) && o.mid.distance(c.mid) <= reach && dir_of(o).dot(d).abs() > 0.8 && (o.mid - c.mid).perp_dot(d).abs() < 6.0
            };
            // A path's crossing: at a road node that is no junction (a
            // footpath meeting the street; mid-block zebras have no node).
            // [r4-crossings] Over a ring as well as a zebra (Harvey's ring
            // had a path's crossing between two junctions' 1.8 m either
            // side of it).
            let path_meet = c.node.is_some_and(|n| !is_junction(roads, n));
            if path_meet && self.crossings.iter().enumerate().any(|(j, o)| beside(j, o, PATH_ZEBRA_NEAR)) {
                close.push(k as u32);
                continue;
            }
            // [r4-crossings] Two junctions a few metres apart along a street
            // set their crosswalks over it side by side (each set back from
            // its own junction towards the other): the first one serves.
            if !path_meet && c.node.is_some() && self.crossings.iter().enumerate().any(|(j, o)| j < k && o.node.is_some() && o.node != c.node && beside(j, o, CROSSING_MIN_GAP)) {
                close.push(k as u32);
            }
        }
        for k in close {
            self.close_crossing(k);
        }
    }

    /// The node grid and the crossing lookup, after nodes were added.
    pub(super) fn reindex(&mut self) {
        self.forget_routes();
        self.index = Grid::new(NODE_CELL, self.nodes.iter().map(|n| (n.pos, n.pos)));
        self.cross_at.clear();
        for (k, c) in self.crossings.iter().enumerate() {
            let (pa, pb) = (self.nodes[c.a as usize].pos, self.nodes[c.b as usize].pos);
            self.cross_at.insert(pos_key(pa, pb), k as u32);
            self.cross_at.insert(pos_key(pb, pa), k as u32);
        }
        self.raised_at = self.nodes.iter().filter(|n| n.level != 0.0).map(|n| ((n.pos.x.to_bits(), n.pos.y.to_bits()), n.level)).collect();
        self.on_deck_at = self.nodes.iter().map(|n| ((n.pos.x.to_bits(), n.pos.y.to_bits()), (n.deck, n.lifted, n.on))).collect();
    }

    /// [tools] Put the Intersection editor's crosswalk upgrades on the
    /// crossings they were made for (matched by position and the street's
    /// direction): a push button, or a footbridge with its raised walkway.
    pub fn apply_upgrades(&mut self, rules: &[crate::junctions::CrossingRule], roads: &RoadNetwork) {
        self.forget_routes();
        use crate::junctions::CrossingUpgrade;
        self.unbuilt_footbridges.clear();
        if rules.is_empty() {
            return;
        }
        // Crossings the player set up themselves (a footbridge does not
        // take those away when it replaces its neighbours).
        let mut ruled = vec![false; self.crossings.len()];
        let mut removed: Vec<u32> = Vec::new();
        for k in 0..self.crossings.len() {
            let c = &self.crossings[k];
            if c.kind == CrossingKind::Jay || roads.try_segment(c.segment).is_none() {
                continue;
            }
            let (s0, s1) = roads.segment_points(c.segment);
            let dir = (s1 - s0).normalize_or_zero();
            let Some(rule) = rules.iter().find(|r| r.at.distance(c.mid) < 2.0 && r.dir.dot(dir).abs() > 0.9) else { continue };
            ruled[k] = true;
            match rule.upgrade {
                CrossingUpgrade::None => {}
                CrossingUpgrade::Button => {
                    let c = &mut self.crossings[k];
                    c.button = true;
                    // [walk-crossings] A button over a slip road's mouth
                    // (or a roundabout's lanes) makes it a proper crossing:
                    // marked, with its own light.
                    if c.kind == CrossingKind::Informal {
                        c.kind = CrossingKind::Zebra;
                        c.shut = false;
                    }
                }
                CrossingUpgrade::Footbridge => {
                    // [footbridge] The bridge replaces the crosswalk under
                    // it: everyone crossing here climbs over, and nobody
                    // waits in the road. [2026-12-03] Always (Harvey: no
                    // option to keep the crosswalk under a footbridge; a
                    // kept one in an older save is closed too).
                    // [r40-junction] Where an edit left no room for it, the
                    // crosswalk stays (the player's upgrade is kept, and the
                    // bridge comes back when the streets give it room).
                    if self.add_footbridge(k as u32, roads) {
                        self.close_crossing(k as u32);
                    } else {
                        self.unbuilt_footbridges.push(self.crossings[k].mid);
                    }
                }
                // [walk-crossings] No crossing here: walkers go round.
                CrossingUpgrade::Removed => {
                    self.close_crossing(k as u32);
                    removed.push(k as u32);
                }
            }
        }
        // [walk-crossings] A footbridge replaces the other crosswalks over
        // its street close by (Harvey's flag: a zebra a few metres from a
        // footbridge stayed, and everyone used it), and nobody plans a
        // jaywalk next to a bridge or where the player removed a crossing.
        let dir_of = |c: &Crossing| {
            let (s0, s1) = roads.segment_points(c.segment);
            (s1 - s0).normalize_or_zero()
        };
        // (middle, street direction, the junction, how far it replaces
        // crosswalks, how far it shadows jaywalks)
        let mut shadows: Vec<(Vec2, Vec2, Option<NodeId>, f32, f32)> = Vec::new();
        for f in &self.footbridges {
            let c = &self.crossings[f.crossing as usize];
            shadows.push((c.mid, dir_of(c), c.node, FOOTBRIDGE_REPLACES, JAY_BRIDGE_SHADOW));
        }
        for &k in &removed {
            let c = &self.crossings[k as usize];
            shadows.push((c.mid, dir_of(c), c.node, 0.0, JAY_REMOVED_SHADOW));
        }
        if !shadows.is_empty() {
            let bridged: Vec<bool> = self.crossings.iter().map(|c| c.bridged).collect();
            for k in 0..self.crossings.len() {
                let c = &self.crossings[k];
                if c.closed || bridged[k] || roads.try_segment(c.segment).is_none() {
                    continue;
                }
                let jay = c.kind == CrossingKind::Jay;
                if !jay && ruled[k] {
                    continue;
                }
                let dir = dir_of(c);
                // The bridge's own junction keeps its other arms' crosswalks.
                let near = shadows.iter().any(|&(mid, d, node, replace, shadow)| {
                    let reach = if jay { shadow } else { replace };
                    let same_junction = !jay && node.is_some() && node == c.node;
                    reach > 0.0 && !same_junction && dir.dot(d).abs() > 0.8 && c.mid.distance(mid) <= reach && (c.mid - mid).perp_dot(d).abs() < 6.0
                });
                if near {
                    self.close_crossing(k as u32);
                }
            }
        }
        self.fit_stair_heads();
        self.walk_around_stairs(roads);
        self.reindex();
    }
}

/// [r45-crowd] Which of the ways that meet at road node `n` something at `p`
/// is beside, and how far along it: the one whose edge is nearest, streets
/// before paths.
fn arm_beside(roads: &RoadNetwork, n: NodeId, p: Vec2) -> Option<(SegmentId, f32)> {
    let arms = roads.node(n).segments.iter().filter_map(|&s| {
        let arm = roads.try_segment(s).filter(|g| g.walkable() && !g.tunnel)?;
        let (a, b) = roads.segment_points(s);
        let (t, q) = geom::project_on_segment(p, a, b);
        Some(((s, t), !arm.is_street(), q.distance(p) - arm.half_width()))
    });
    arms.min_by(|x, y| x.1.cmp(&y.1).then(x.2.total_cmp(&y.2))).map(|x| x.0)
}

/// [r45-crowd] The way something at `p` is beside, looked for from `on`: past
/// that one's end along those that go on from there. (A junction's corners,
/// and the stairs of a footbridge past one, all had the height of the
/// junction's middle: on a slope people walked a meter over the sidewalk.)
pub(super) fn way_beside(roads: &RoadNetwork, on: Option<(SegmentId, f32)>, p: Vec2) -> Option<(SegmentId, f32)> {
    let mut at = on?;
    for _ in 0..4 {
        let Some(way) = roads.try_segment(at.0) else { break };
        let (a, b) = roads.segment_points(at.0);
        at.1 = geom::project_on_segment(p, a, b).0;
        let end = if at.1 <= 0.0 { way.a } else if at.1 >= 1.0 { way.b } else { break };
        match arm_beside(roads, end, p).filter(|next| next.0 != at.0) {
            Some(next) => at = next,
            None => break,
        }
    }
    Some(at)
}
