//! Heights: water crossings, lot grading, the ground graded round the roads,
//! and how high things stand on it.

use super::*;
use crate::roads::TERRAIN_FIT_WARN;

/// [stable-parcels] How far a lot's street may move up or down before its
/// pad follows, m.
const PAD_HOLD: f32 = 0.3;
/// [stable-parcels] The same for the ground under the player's buildings.
const CITY_PAD_HOLD: f32 = 1.0;
/// [r46-tables] How far past the corner on the inside of a bend a street that has
/// heights between its nodes is back at its own (they lie every 4 m), m.
const BACK_ON: f32 = 4.0;

impl World {
    /// Insert a vertex wherever a polyline crosses a waterline, set back a
    /// few metres onto the bank, so the stretch over the water becomes its
    /// own segments: the bridge.
    pub(in crate::world) fn split_at_water(&self, points: &[Vec2]) -> Vec<Vec2> {
        if self.landscape.is_flat() || points.len() < 2 {
            return points.to_vec();
        }
        let mut out = vec![points[0]];
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = a.distance(b);
            if len < 1.0 {
                out.push(b);
                continue;
            }
            let dir = (b - a) / len;
            let steps = (len / 3.0).ceil() as usize;
            let mut wet = self.landscape.is_water(a);
            for k in 1..=steps {
                let t = (k as f32 / steps as f32) * len;
                let p = a + dir * t;
                let now = self.landscape.is_water(p);
                if now != wet {
                    // Entering: the abutment before the water; leaving: after it.
                    let s = if now { (t - 3.0 - ABUTMENT).max(0.0) } else { (t + ABUTMENT).min(len) };
                    let q = a + dir * s;
                    if out.last().is_none_or(|l| l.distance(q) > 2.0) && q.distance(b) > 2.0 {
                        out.push(q);
                    }
                    wet = now;
                }
            }
            out.push(b);
        }
        out
    }

    /// Flag every segment whose middle is over water, and every segment
    /// the player drew well above the ground (a viaduct: a deck too).
    pub(in crate::world) fn mark_bridges(&mut self) {
        Self::mark_bridges_on(&self.landscape, &mut self.roads);
    }

    /// `mark_bridges` of `roads` (laid for a plan, not the city's yet).
    pub(in crate::world) fn mark_bridges_on(land: &crate::landscape::Landscape, roads: &mut RoadNetwork) {
        for k in 0..roads.segments.len() {
            let id = SegmentId(k as u32);
            if roads.try_segment(id).is_some() {
                Self::mark_bridge(land, roads, id);
            }
        }
    }

    /// `mark_bridges_on` for one piece.
    pub(in crate::world) fn mark_bridge(land: &crate::landscape::Landscape, roads: &mut RoadNetwork, id: SegmentId) {
        let (a, b) = roads.segment_points(id);
        let wet = !land.is_flat() && [0.25, 0.5, 0.75].iter().filter(|&&t| land.is_water(a.lerp(b, t))).count() >= 2;
        let seg = roads.segment(id);
        let (la, lb) = (roads.node(seg.a).level, roads.node(seg.b).level);
        let viaduct = la.max(lb) >= crate::roads::VIADUCT_LEVEL;
        // Under the water a tunnel is still a tunnel.
        let tunnel = la.max(lb) <= crate::roads::TUNNEL_LEVEL;
        let s = &mut roads.segments[id.0 as usize];
        s.bridge = (wet && !tunnel) || viaduct;
        s.viaduct = viaduct && !wet;
        s.tunnel = tunnel;
    }

    /// Rivers, lakes and the sea, ready for cutting parcels.
    pub(in crate::world) fn water_mask(&self) -> WaterMask {
        if self.landscape.is_flat() {
            return WaterMask::default();
        }
        WaterMask::new(&self.landscape.water_polygons())
    }

    /// Mark lots on ground too steep to level (a cliff, or more rise than
    /// one terrace takes) or in the water unusable. Ordinary hillsides are
    /// graded: the lot's pad is levelled to its street (`Ground`).
    pub(in crate::world) fn grade_lots(&mut self) {
        if self.landscape.is_flat() {
            return;
        }
        // [r19-nature] A nature park is not levelled: any slope will do
        // (not the water); and a park too steep to level is one.
        // Its rough parcels made it landlocked when the lots were cut: it
        // is judged again by its outline and ways alone.
        let nature = self.nature_lots_planned();
        let land = &self.landscape;
        let roads = &self.roads;
        for (id, l) in self.lots.iter_mut() {
            if l.land_use == LandUse::Park && !l.shore.beach && (nature.contains(&id) || super::nature_park::too_steep_to_level(land, l)) {
                l.landlocked = land.is_water(l.center) || crate::zoning::landlocked_why(l.land_use, &l.polygon, roads).is_some();
                continue;
            }
            if l.landlocked {
                continue;
            }
            if land.lot_ground_problem(&l.polygon, l.center).is_some() {
                l.landlocked = true;
            }
        }
    }

    /// [island-lots] Half-side of the square parcels are cut in: the
    /// configured buildable square (`half_extent`), grown on a landscape to
    /// take in every street and path drawn past it (an island off the
    /// coast) with its parcels, in steps of 100 m, up to the edge of the map.
    /// Derived from the roads alone, so it is the same after a load.
    pub fn parcel_half(&self) -> f32 {
        let base = self.config.half_extent;
        if self.landscape.is_flat() {
            return base;
        }
        // [r4-tiles] Out to the edge of the land bought.
        let edge = self.landscape.land_half();
        let mut r = base;
        for (id, s) in self.roads.alive_segments() {
            if s.is_rail() || s.fronts_nothing() {
                continue;
            }
            let (a, b) = self.roads.segment_points(id);
            for p in [a, b] {
                let c = p.x.abs().max(p.y.abs());
                if c < edge {
                    r = r.max(c + crate::zoning::PARCEL_REACH + s.half_width() + 10.0);
                }
            }
        }
        ((r / 100.0).ceil() * 100.0).min(edge - 100.0).max(base)
    }

    /// [island-lots] Half-side of the built-ground raster: the parcels'
    /// square and 200 m round it (as it always was round `half_extent`),
    /// so every lot's pad is levelled into the ground.
    pub fn ground_half(&self) -> f32 {
        (self.parcel_half() + 200.0).min(self.landscape.land_half())
    }

    /// [sweep-sim] Half extent of the land-value and estate-pressure grids
    /// with `cell`-sized cells: the old `half_extent + 200` on a flat map,
    /// out to the whole buildable land otherwise (lots on far islands, see
    /// [`parcel_half`](Self::parcel_half)). Grown by whole cells so the
    /// cells of the old grid stay where they were. Fixed per map, so the
    /// grids are not resized as roads reach further out.
    pub fn grid_half(&self, cell: f32) -> f32 {
        let base = self.config.half_extent + 200.0;
        let reach = self.landscape.land_half();
        if self.landscape.is_flat() || reach <= base || cell <= 0.0 {
            return base;
        }
        base + ((reach - base) / cell).ceil() * cell
    }

    /// [sweep-sim] Grow an old save's land-value and pressure grids to
    /// [`grid_half`](Self::grid_half).
    pub(in crate::world) fn grow_grids(&mut self) {
        let lv = self.grid_half(self.land_value.cell);
        if lv > self.land_value.half + 1.0 && !self.land_value.grow_to(lv) {
            self.land_value.set(crate::land_value::LandValue::new(lv, self.land_value.cell));
        }
        let pr = self.grid_half(crate::estate::PRESSURE_CELL);
        if pr > self.estate.pressure.half + 1.0 && !self.estate.pressure.grow_to(pr) {
            self.estate.pressure = crate::estate::Pressure::new(pr);
        }
        // [r24-tiles] And the district grid over the land bought.
        self.fit_district_grid();
    }

    /// Heights of the road nodes, then the built ground from them.
    ///
    /// Every node starts on the ground plus the level it was drawn at. Nodes
    /// drawn off the ground (a viaduct, a cutting) are held there; the rest
    /// are eased so no way is steeper than its grade: lowered towards a
    /// cutting next to them, raised otherwise (fill and embankment). Where
    /// two ways cross grade-separated and the upper is not clear of the
    /// lower by `UNDERPASS_CLEARANCE` (the highway at grade with a street,
    /// say), the upper way's vertex over the crossing is lifted until it is,
    /// and its approaches ramp up to it. [sc-street] A crossing of two ways
    /// from an older save keeps the 4.5 m it was built to
    /// (`landscape::crossing_clearance`): loading reshapes nothing.
    pub(in crate::world) fn rebuild_ground(&mut self) {
        let job = self.rebuild_road_heights();
        let built = crate::prof!("gb.build", self.ground_for(&job));
        self.set_ground(built);
    }

    /// The lots whose ground is graded as one: [r46-estates] the plots of each
    /// housing estate, [r46-parks] and the lots of each park.
    pub(crate) fn gardens(&self) -> Vec<crate::landscape::Garden> {
        let mut all = self.housing_gardens();
        all.extend(self.park_gardens());
        all
    }

    /// The ground graded again where such lots changed: a plot joined an estate
    /// or left it, a park was laid out anew.
    pub(in crate::world) fn level_gardens(&mut self) {
        if !self.landscape.is_flat() && crate::landscape::gardens_key(&self.gardens()) != self.ground.gardens {
            self.rebuild_ground();
        }
    }

    /// [r45-raised] How the pieces `made` of a road laid into `net` for its
    /// hologram lie where they leave a highway or a street, as they will once
    /// built: the heights `z` of its nodes, set, and those between them.
    pub fn settle_preview(&self, net: &RoadNetwork, made: &[SegmentId], z: &mut [f32]) -> std::collections::BTreeMap<SegmentId, Vec<(f32, f32)>> {
        let floor = if self.landscape.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let crossings = net.grade_crossings_near(made);
        let to_clear: Vec<(&crate::roads::Crossing, f32)> = crossings.iter().map(|c| (c, crate::landscape::crossing_clearance(net, c))).collect();
        super::way_ends::level_rings(net, z, Some(made));
        super::way_ends::Town { land: &self.landscape, roads: net, least: &[], floor, crossings: &to_clear }.settle(z, Some(made))
    }

    /// [r33-edit] `rebuild_ground` up to the ground itself: the road
    /// heights (and the ramps put on piers), and what the ground's grading
    /// takes besides the roads and lots (`GroundJob`).
    pub(in crate::world) fn rebuild_road_heights(&mut self) -> GroundJob {
        let land = &self.landscape;
        let flat = land.is_flat();
        let floor = if flat { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let roads = &self.roads;
        // Out past the map a way to elsewhere keeps the level it had at
        // the edge: the far hills are cut and filled for it.
        let edge = land.land_half();
        let mut z: Vec<f32> = roads.nodes.iter().map(|nd| land.height(nd.pos.clamp(Vec2::splat(-edge), Vec2::splat(edge))).max(floor) + nd.level).collect();
        let mut fixed: Vec<bool> = roads.nodes.iter().map(|nd| nd.level != 0.0).collect();
        let mut least = vec![f32::NEG_INFINITY; z.len()];
        if !flat {
            super::way_ends::level_rings(roads, &mut z, None);
            // Bridge ends stand at deck height; the approaches ramp up to them.
            for (_, seg) in roads.alive_segments() {
                if seg.bridge && !seg.viaduct {
                    let deck = WATER_LEVEL + BRIDGE_CLEARANCE;
                    for k in [seg.a.0 as usize, seg.b.0 as usize] {
                        z[k] = z[k].max(deck);
                        least[k] = deck;
                    }
                }
            }
        }
        let segs: Vec<(usize, usize, f32, f32)> = roads
            .alive_segments()
            .map(|(id, s)| {
                let (a, b) = roads.segment_points(id);
                let grade = segment_grade(roads, s);
                (s.a.0 as usize, s.b.0 as usize, super::way_ends::climbs_for(roads, id, a.distance(b), grade), grade)
            })
            .collect();
        let crossings = crate::prof!("gh.crossings", roads.grade_crossings());
        let seg_z = |z: &[f32], (sid, t): (SegmentId, f32)| {
            let s = roads.segment(sid);
            z[s.a.0 as usize] + (z[s.b.0 as usize] - z[s.a.0 as usize]) * t
        };
        // [r14-cliffs] How far each node may be cut into the land or
        // raised above it (`node_earthwork_band`); none on the flat map.
        let band: Vec<(f32, f32)> = if flat {
            Vec::new()
        } else {
            roads.nodes.iter().enumerate().map(|(k, nd)| node_earthwork_band(roads, k, land.height(nd.pos.clamp(Vec2::splat(-edge), Vec2::splat(edge))).max(floor))).collect()
        };
        let clearances: Vec<f32> = crossings.iter().map(|c| crate::landscape::crossing_clearance(roads, c)).collect();
        for _ in 0..6 {
            ease_heights(&mut z, &fixed, &least, &segs, &band);
            let mut lifted = false;
            for (c, &clearance) in crossings.iter().zip(&clearances) {
                let (zu, zl) = (seg_z(&z, c.upper), seg_z(&z, c.lower));
                // Clear, either way up: the other way may pass over where the
                // land carries it (a street on a hill over the highway in its
                // valley), but not on a long fill that merely spans the gap.
                let on_land = zl <= land.height(c.at).max(floor) + 1.0;
                if zu - zl >= clearance - 0.01 || (on_land && zl - zu >= clearance - 0.01) {
                    continue;
                }
                let s = roads.segment(c.upper.0);
                let vertex = if c.upper.1 < 0.02 { Some(s.a.0 as usize) } else if c.upper.1 > 0.98 { Some(s.b.0 as usize) } else { None };
                // Only a way at grade is lifted: one the player set at a
                // level keeps it (the tool warns about it).
                if let Some(k) = vertex.filter(|&k| !fixed[k]) {
                    z[k] = zl + clearance + 0.01;
                    fixed[k] = true;
                    lifted = true;
                }
            }
            if !lifted {
                break;
            }
        }
        // [r45-raised] What leaves a highway or a greater street stays level
        // with it until it is clear of it.
        let to_clear: Vec<(&crate::roads::Crossing, f32)> = crossings.iter().zip(clearances.iter().copied()).collect();
        let settled = crate::prof!("gh.ends", super::way_ends::Town { land, roads, least: &least, floor, crossings: &to_clear }.settle(&mut z, None));
        // A ramp that has to climb well above the land (to the highway's
        // embankment, onto a deck) stands on piers rather than on earth.
        let ramps: Vec<SegmentId> = self
            .roads
            .alive_segments()
            .filter(|(_, s)| !s.bridge && !s.tunnel && s.ramp)
            .filter(|(_, s)| [s.a, s.b].iter().any(|&n| z[n.0 as usize] - (land.height(self.roads.node(n).pos).max(floor)) >= crate::roads::VIADUCT_LEVEL))
            .map(|(id, _)| id)
            .collect();
        for id in ramps {
            let s = &mut self.roads.segments[id.0 as usize];
            s.bridge = true;
            s.viaduct = true;
        }
        self.relief = !flat || z.iter().any(|h| h.abs() > 1e-3) || self.roads.alive_segments().any(|(_, s)| s.bridge);
        // [r42-bridges] Each bridge over water laid out as its kind, and its
        // deck's crest put into the heights (a plain girder deck is level).
        // Only a bridge that meets no other has one, so no other way's
        // height is read at a node a crest lifts.
        let spans = crate::prof!("gh.bridges", crate::bridges::spans_of(&self.landscape, &self.roads, |b| self.kind_of_span(b), |_| true, |n| z[n.0 as usize], &crossings));
        let level = z.clone();
        for b in spans.iter().filter(|b| b.layout.crest > 0.0) {
            for (k, n) in b.nodes.iter().enumerate().skip(1).take(b.nodes.len() - 2) {
                z[n.0 as usize] = z[n.0 as usize].max(b.profile(b.at[k]));
            }
        }
        self.road_z = z;
        self.road_inner = crate::prof!("gh.inner", inner_heights(&self.landscape, &self.roads, &self.road_z, floor, &crossings));
        for (sid, samples) in settled {
            self.road_inner[sid.0 as usize] = samples;
        }
        for b in spans.iter().filter(|b| b.layout.crest > 0.0) {
            let step = (b.len() / 40.0).clamp(5.0, 25.0);
            for (k, &(sid, forward)) in b.pieces.iter().enumerate() {
                let len = b.at[k + 1] - b.at[k];
                let m = (len / step).ceil().max(1.0) as usize;
                let (za, zb) = (level[b.nodes[k].0 as usize], level[b.nodes[k + 1].0 as usize]);
                let mut inner: Vec<(f32, f32)> = (1..m)
                    .map(|j| {
                        let t = j as f32 / m as f32;
                        (t, b.profile(b.at[k] + len * t).max(za + (zb - za) * t))
                    })
                    .collect();
                if !forward {
                    inner.reverse();
                    inner.iter_mut().for_each(|s| s.0 = 1.0 - s.0);
                }
                self.road_inner[sid.0 as usize] = inner;
            }
        }
        self.bridges.standing = spans.iter().map(|b| crate::bridges::Standing { line: b.line.clone(), way: b.crossing.way, hw: b.crossing.hw, kind: b.kind }).collect();
        self.bridges.spans = spans;
        // [stable-parcels] The player's buildings' ground is levelled last.
        let mut locked: Vec<LotId> = self.lots.iter().filter(|(_, l)| self.is_city_ground(l)).map(|(id, _)| id).collect();
        locked.sort();
        // [F16] A dock's yard is levelled at the waterside (its own ground's
        // height, at least the bank): levelled to its street, a marina at
        // the foot of a hill stood metres up in the air over its boats.
        let mut pad_at: HashMap<LotId, f32> = HashMap::new();
        if !self.landscape.is_flat() {
            for l in self.ports.ports.values().filter_map(|p| p.lot) {
                let Some(lot) = self.lots.get(l) else { continue };
                let mean = lot.polygon.iter().map(|c| self.landscape.height(*c)).sum::<f32>() / lot.polygon.len().max(1) as f32;
                pad_at.insert(l, mean.max(crate::landscape::BANK_HEIGHT));
            }
            // [r19-beach] (BF4) A public beach lies at the water, at the bank's
            // height: levelled to its street (metres up on a raised shore
            // road) its sand stood over the sea on a quay wall. The step up
            // to the street is at the back of the sand, where a promenade
            // wall belongs.
            for (id, lot) in self.lots.iter() {
                if lot.shore.beach {
                    pad_at.insert(id, crate::landscape::BANK_HEIGHT);
                }
            }
            // [airport] The field is levelled to the height it was planned at.
            for a in self.airports.airports.values() {
                if let Some(l) = a.lot {
                    pad_at.insert(l, a.level);
                }
            }
        }
        // [stable-parcels] A lot kept through the works keeps its pad while
        // its street's height moves by no more than `PAD_HOLD` (the heights
        // are eased over the whole network, so a road laid far off shifts
        // them by millimetres): nothing far from the works rises or sinks.
        for (id, lot) in self.lots.iter() {
            if pad_at.contains_key(&id) {
                continue;
            }
            let Some(&old) = self.ground.pads.get(&id) else { continue };
            let now = crate::landscape::lot_pad(&self.roads, &self.road_z, &self.road_inner, lot, &self.landscape);
            // The player's own buildings hold theirs further: a road
            // regraded nearby does not lift or sink a plant.
            let hold = if self.is_city_ground(lot) { CITY_PAD_HOLD } else { PAD_HOLD };
            if (now - old).abs() <= hold {
                pad_at.insert(id, old);
            }
        }
        GroundJob { locked, pad_at, gardens: self.gardens(), half: self.ground_half(), whole: crate::roads::full_rebuild() }
    }

    /// [r33-edit] The ground for the roads and lots as they stand
    /// (`rebuild_road_heights` first): regraded only where its inputs
    /// changed (Step 6.3).
    pub(in crate::world) fn ground_for(&self, job: &GroundJob) -> crate::landscape::Ground {
        ground_of(job, &self.ground, &self.landscape, &self.roads, &self.road_z, &self.road_inner, &self.lots)
    }

    /// [r33-edit] The ground built (`ground_for`) put in place.
    pub(in crate::world) fn set_ground(&mut self, built: crate::landscape::Ground) {
        // [r46-estates] The ground of an estate is drawn with its blocks.
        let key = |g: &crate::landscape::Ground, l: LotId| g.graded.get(&l).map(|g| g.key());
        let mut graded: Vec<LotId> = built.graded.keys().chain(self.ground.graded.keys()).copied().filter(|l| key(&built, *l) != key(&self.ground, *l)).collect();
        graded.sort_unstable();
        graded.dedup();
        for bid in graded.into_iter().filter_map(|l| self.lots.get(l)?.building) {
            self.events.push(SimEvent::BuildingChanged(bid));
        }
        crate::prof!("gb.set", self.ground.set(built));
        // [attractions] A pleasure pier's deck is walked on over the water.
        self.add_pier_decks();
    }

    /// [pt-visual] How deep an at-grade leg from `a` (height `za`) to `b`
    /// (`zb`) would cut into the land (positive) or stand on a fill above
    /// it (negative), at its worst: sampled every 8 m against the road the
    /// sim would build. A highway, a railway or a slip road runs straight
    /// between its ends' heights; a street follows the land within its
    /// grade from either end (as `inner_heights` lays it).
    pub fn leg_earthwork(&self, a: Vec2, b: Vec2, za: f32, zb: f32, spec: crate::roads::WaySpec) -> f32 {
        let kind = spec.kind;
        let highway = spec.laying().highway;
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let len = a.distance(b);
        if len < 1.0 {
            return 0.0;
        }
        // [r4-hillside] A town street follows the land at its own grade.
        let grade = land_grade(spec);
        let straight = highway || kind == RoadKind::Rail;
        let n = (len / 8.0).ceil().max(1.0) as usize;
        let mut worst = 0.0f32;
        for k in 1..n {
            let t = k as f32 / n as f32;
            let p = a.lerp(b, t);
            // [r42-bridges] Over water it is on a bridge, not on earth.
            if land.is_water(p) {
                continue;
            }
            let natural = land.height(p).max(floor);
            let road = if straight {
                za + (zb - za) * t
            } else {
                let (da, db) = (len * t, len * (1.0 - t));
                let lo = (za - grade * da).max(zb - grade * db);
                let hi = (za + grade * da).min(zb + grade * db);
                if lo <= hi { natural.clamp(lo, hi) } else { 0.5 * (lo + hi) }
            };
            let e = natural - road;
            if e.abs() > worst.abs() {
                worst = e;
            }
        }
        worst
    }

    /// [r22-hills] The heights the network would ease the points of an
    /// at-grade way to (`ease_heights`): each point within
    /// `BENCH_EARTHWORK` of the land (cut or fill, under the network's
    /// `STREET_EARTHWORK_MAX` band), each at-grade leg within `land_grade`
    /// where that fits, kept as close to the land as it can. A point the
    /// player set at a level stays at it. None where no such heights fit.
    pub fn eased_profile(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Option<Vec<f32>> {
        let kind = spec.kind;
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let n = points.len();
        if n == 0 {
            return Some(Vec::new());
        }
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let nat: Vec<f32> = points.iter().map(|p| land.height(*p).max(floor)).collect();
        let grade = land_grade(spec);
        let mut lo: Vec<f32> = (0..n).map(|i| if lv(i) != 0.0 { nat[i] + lv(i) } else { nat[i] - BENCH_EARTHWORK }).collect();
        let mut hi: Vec<f32> = (0..n).map(|i| if lv(i) != 0.0 { nat[i] + lv(i) } else { nat[i] + BENCH_EARTHWORK }).collect();
        let step = |i: usize| -> f32 {
            let g = if lv(i) == 0.0 && lv(i + 1) == 0.0 { grade } else { way_grade(kind) };
            points[i].distance(points[i + 1]) * g
        };
        for i in 0..n - 1 {
            lo[i + 1] = lo[i + 1].max(lo[i] - step(i));
            hi[i + 1] = hi[i + 1].min(hi[i] + step(i));
        }
        for i in (0..n - 1).rev() {
            lo[i] = lo[i].max(lo[i + 1] - step(i));
            hi[i] = hi[i].min(hi[i + 1] + step(i));
        }
        if (0..n).any(|i| lo[i] > hi[i] + 1e-3) {
            return None;
        }
        let mut z = vec![0.0; n];
        z[0] = nat[0].clamp(lo[0], hi[0]);
        for i in 1..n {
            let (a, b) = (lo[i].max(z[i - 1] - step(i - 1)), hi[i].min(z[i - 1] + step(i - 1)));
            z[i] = if a <= b { nat[i].clamp(a, b) } else { 0.5 * (a + b) };
        }
        Some(z)
    }

    /// [r22-hills] A short at-grade leg (a hairpin's bend) the land climbs
    /// steeper than the kind takes over, which the network still lays within
    /// the grade by easing its ends onto a small bench (`eased_profile`):
    /// the way's grade there. None for a long leg or one that does not fit.
    pub fn benched_climb(&self, points: &[Vec2], z: Option<&[f32]>, i: usize, spec: crate::roads::WaySpec) -> Option<f32> {
        let z = z?;
        let len = points[i].distance(points[i + 1]);
        if !(1.0..=BENCH_LEG).contains(&len) || z.len() != points.len() {
            return None;
        }
        let g = (z[i + 1] - z[i]).abs() / len;
        let ok = g <= land_grade(spec) + 0.005 && self.leg_earthwork(points[i], points[i + 1], z[i], z[i + 1], spec).abs() < TERRAIN_FIT_WARN;
        ok.then_some(g)
    }

    /// [r4-hillside] The steepest the land climbs along the leg `a`-`b`,
    /// over any 20 m of it (the whole leg if shorter): what a way laid on
    /// the land there would have to climb.
    pub fn land_climb(&self, a: Vec2, b: Vec2) -> f32 {
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let len = a.distance(b);
        if len < 1.0 || land.is_flat() {
            return 0.0;
        }
        let window = len.min(20.0);
        let n = (len / 5.0).ceil().max(1.0) as usize;
        let h: Vec<f32> = (0..=n).map(|k| land.height(a.lerp(b, k as f32 / n as f32)).max(floor)).collect();
        let span = ((window / len) * n as f32).round().max(1.0) as usize;
        let ds = len / n as f32;
        (0..=n.saturating_sub(span)).map(|k| (h[k + span] - h[k]).abs() / (span as f32 * ds)).fold(0.0, f32::max)
    }

    /// [r4-hillside] A zig-zag up the slope between the ends of a way drawn
    /// from `a` to `b` that would climb faster than its kind allows: the
    /// points of a switchback whose legs each climb within the grade, or
    /// None when the straight way is gentle enough already (or the land is
    /// flat, or no zig-zag of reasonable width fits on dry land). The Road
    /// tool offers it (a button in its pane) and the API returns it with the warnings.
    ///
    /// [r19-hills] The route search (`World::hill_route`: any reachable
    /// hill, winding with hairpins, round the city's buildings) first; the
    /// fixed zig-zag below only where that finds nothing.
    pub fn switchback(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<Vec<Vec2>> {
        match self.hill_route(a, b, spec) {
            Some(Ok(r)) => Some(r.points),
            _ => self.fixed_switchback(a, b, spec),
        }
    }

    /// [r4-hillside] The fixed zig-zag: a straight two-point leg at most
    /// 3 hairpin widths wide and 16 legs, every leg within the grade.
    pub fn fixed_switchback(&self, a: Vec2, b: Vec2, spec: crate::roads::WaySpec) -> Option<Vec<Vec2>> {
        let kind = spec.kind;
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail {
            return None;
        }
        let floor = crate::landscape::BANK_HEIGHT;
        let grade = land_grade(spec) * 0.85;
        let d = a.distance(b);
        if d < 10.0 {
            return None;
        }
        let rise = (land.height(b).max(floor) - land.height(a).max(floor)).abs();
        if rise <= d * grade / 0.85 {
            return None;
        }
        let u = (b - a) / d;
        let v = u.perp();
        let need = rise / grade;
        // Half the zig-zag's width: room for a hairpin turn.
        let hw = spec.widths().carriageway;
        let half = if kind == RoadKind::Path { 14.0 } else { (hw * 5.0).max(24.0) };
        let leg_len = |n: usize, w: f32| {
            let along = d / n as f32;
            // First and last legs go half way across, the rest all the way.
            let inner = (along * along + (2.0 * w) * (2.0 * w)).sqrt();
            let outer = (along * along + w * w).sqrt();
            if n == 1 { d } else { 2.0 * outer + (n as f32 - 2.0) * inner }
        };
        let mut best = None;
        for w in [half, half * 1.5, half * 2.0, half * 3.0] {
            let Some(n) = (2..=16).find(|&n| leg_len(n, w) >= need) else { continue };
            let pts: Vec<Vec2> = (0..=n)
                .map(|k| {
                    let s = if k == 0 || k == n { 0.0 } else if k % 2 == 1 { 1.0 } else { -1.0 };
                    a + u * (d * k as f32 / n as f32) + v * (s * w)
                })
                .collect();
            if pts.iter().any(|p| land.is_water(*p)) {
                continue;
            }
            // Each leg within the grade on the land (with a little slack:
            // the land is not a plane).
            // Each leg within the kind's grade on the land as it lies (its
            // steepest 20 m, as the warning judges it).
            let ok = pts.windows(2).all(|p| self.land_climb(p[0], p[1]) <= grade / 0.85 + 0.01);
            if ok {
                best = Some(pts);
                break;
            }
        }
        best
    }
    /// Height of the road at a point on a segment.
    pub fn road_height(&self, sid: SegmentId, t: f32) -> f32 {
        crate::landscape::way_height(&self.roads, &self.road_z, &self.road_inner, sid, t)
    }

    /// [r46-tables] The height of the street `sid` under something at `p`, which is
    /// beside it at `t`: the street's own there; but on the inside of a bend, midway
    /// between its two legs where their lanes meet, and from there evenly back to the
    /// leg's own, as the asphalt is drawn (`nd_procgen::street::profile`). (By the
    /// nearer leg alone, everybody who went around a bend of a hill street hopped up
    /// or down in the middle of it.)
    pub fn height_on(&self, sid: SegmentId, t: f32, p: Vec2) -> f32 {
        let own = self.road_height(sid, t);
        match self.roads.try_segment(sid).filter(|s| self.relief && s.is_street()) {
            Some(s) => [s.a, s.b].into_iter().find_map(|n| self.height_in_bend(n, p)).unwrap_or(own),
            None => own,
        }
    }

    /// `height_on` on the inside of the bend at `n`, as far as the one leg's height
    /// tells there on the other; None where it does not, or `n` is no bend.
    fn height_in_bend(&self, n: NodeId, p: Vec2) -> Option<f32> {
        let roads = &self.roads;
        let mut streets = roads.streets_at(n);
        let (Some(one), Some(two), None) = (streets.next(), streets.next(), streets.next()) else { return None };
        let (at, u, v) = (p - roads.node(n).pos, roads.away_dir(one, n), roads.away_dir(two, n));
        let (cos, sin) = (u.dot(v), u.perp_dot(v).abs());
        if sin < 0.05 {
            return None;
        }
        // The tangent of half the turn: where the lines `l` beside the two legs meet,
        // that many times `l` back along each.
        let half = (1.0 + cos) / sin;
        let inward = |out: Vec2, on: Vec2| at.dot((on - out * cos) / sin);
        let (l1, l2) = (inward(u, v), inward(v, u));
        if l1 <= 0.0 || l2 <= 0.0 {
            return None;
        }
        let (leg, other, s, l) = if l1 <= l2 { (one, two, at.dot(u), l1) } else { (two, one, at.dot(v), l2) };
        let seg = roads.segment(leg);
        let length = |sid: SegmentId| { let (a, b) = roads.segment_points(sid); a.distance(b).max(0.01) };
        let height = |sid: SegmentId, s: f32| { let t = (s / length(sid)).min(1.0); self.road_height(sid, if roads.segment(sid).a == n { t } else { 1.0 - t }) };
        let (len, meet) = (length(leg), l * half);
        // As far on as the drawn edge takes: to the next point of its profile.
        let corner = (seg.half_width() + crate::zoning::SIDEWALK) * half;
        let back = if self.road_inner.get(leg.0 as usize).is_some_and(|i| !i.is_empty()) { meet + BACK_ON } else if corner * 2.0 < len * 0.45 { corner * 2.0 } else { len };
        let share = (back - s) / (back - meet).max(0.1);
        (share > 0.0).then(|| height(leg, s) + 0.5 * (height(other, meet) - height(leg, meet)) * share.min(1.0))
    }

    /// The ground as built at a point: graded under roads and lots, the
    /// natural terrain elsewhere (the bed under open water).
    pub fn ground_height(&self, p: Vec2) -> f32 {
        self.ground.height(&self.landscape, p)
    }

    /// What something standing or driving at `p` stands on: a deck (over
    /// the water, a viaduct, the upper way of an underpass), else the built
    /// ground. Street furniture and the camera are set on this.
    pub fn surface_height(&self, p: Vec2) -> f32 {
        if !self.relief {
            return 0.0;
        }
        if let Some(z) = self.ground.deck_at(p) {
            return z;
        }
        self.ground_or_water(p)
    }

    /// The built ground, or the water's surface where there is water.
    pub(super) fn ground_or_water(&self, p: Vec2) -> f32 {
        let g = self.ground_height(p);
        if !self.landscape.is_flat() && self.landscape.is_water(p) { g.max(WATER_LEVEL) } else { g }
    }

    /// The surface at `p` nearest the height `hint`: the ground or any deck
    /// over it. Something moving along keeps to the level it was on, so a
    /// walker on the street under a viaduct stays under it.
    pub fn surface_height_near(&self, p: Vec2, hint: f32) -> f32 {
        if !self.relief {
            return 0.0;
        }
        let ground = self.ground_or_water(p);
        self.ground.decks_at(p).into_iter().fold(ground, |best, z| if (z - hint).abs() < (best - hint).abs() { z } else { best })
    }

    /// Height a vehicle drives at: the height of the way it is on (or, in
    /// a junction, the way it turns onto), so traffic on a viaduct stays up
    /// and traffic under it stays down whatever passes over where.
    pub fn car_height(&self, car: &crate::traffic::Car) -> f32 {
        self.car_height_at(car, car.pos)
    }

    /// [render] Is the vehicle in a tunnel: on a tunnel's lane, or in a
    /// junction between tunnels? The depth view draws it with the
    /// Underground layer and hides it above ground, whatever its height: a
    /// wreck near a portal, where the cutting is graded down to the road,
    /// used to show above ground and vanish in the Underground view (which
    /// went by height alone).
    pub fn car_in_tunnel(&self, car: &crate::traffic::Car) -> bool {
        let lanes = &self.traffic.net.lanes;
        let tunnel = |lane: crate::traffic::LaneId| match lanes.get(lane as usize).map(|l| &l.kind) {
            Some(crate::traffic::LaneKind::Road { segment, .. }) => Some(self.roads.try_segment(*segment).is_some_and(|s| s.tunnel)),
            _ => None,
        };
        let Some(&here) = car.route.get(car.idx) else { return false };
        match tunnel(here) {
            Some(t) => t,
            // A connector: in the tunnel when the ways on both sides are.
            None => {
                let before = car.idx.checked_sub(1).and_then(|k| car.route.get(k)).copied().and_then(tunnel);
                let after = car.route.get(car.idx + 1).copied().and_then(tunnel);
                before.unwrap_or(false) && after.unwrap_or(before.unwrap_or(false))
            }
        }
    }

    /// The height of the road under a car drawn at `p` somewhere along the
    /// last tick: the road of whichever lane it was on there (the lanes it
    /// passed this tick, and the one ahead), the nearest that `p` lies on.
    /// The renderer interpolates the car's position through the tick, so
    /// its height must follow that position: lifting it to where it ends
    /// the tick (`car_height`) made cars hop up or down a step every tick
    /// on a grade and float or sink by metres on the highway's hills.
    pub fn car_height_at(&self, car: &crate::traffic::Car, p: Vec2) -> f32 {
        if !self.relief {
            return 0.0;
        }
        let lanes = &self.traffic.net.lanes;
        let segment_of = |lane: crate::traffic::LaneId| match lanes.get(lane as usize).map(|l| &l.kind) {
            Some(crate::traffic::LaneKind::Road { segment, .. }) => Some(*segment),
            _ => None,
        };
        // Lanes the car may have been on during the tick: a few back from
        // where it is, and the lane after a connector (a connector has no
        // segment of its own).
        let lo = car.idx.saturating_sub(4);
        let hi = (car.idx + 1).min(car.route.len().saturating_sub(1));
        let mut best: Option<(f32, SegmentId, f32)> = None;
        for k in (lo..=hi.max(lo)).rev() {
            let Some(&lane) = car.route.get(k) else { continue };
            let seg = segment_of(lane).or_else(|| lanes.get(lane as usize).and_then(|l| l.next.first().copied()).and_then(segment_of));
            let Some((sid, s)) = seg.and_then(|sid| self.roads.try_segment(sid).map(|s| (sid, s))) else { continue };
            let (a, b) = self.roads.segment_points(sid);
            let (t, q) = crate::geom::project_on_segment(p, a, b);
            let d = q.distance(p);
            if d <= s.half_width() + 8.0 && best.is_none_or(|(bd, ..)| d < bd - 0.01) {
                best = Some((d, sid, t));
            }
        }
        if let Some((_, sid, t)) = best {
            return self.height_on(sid, t, p);
        }
        self.surface_height_near(p, self.ground_height(p))
    }

    /// [r30-junctions] (PT31-31) The height of the road a lane runs on at
    /// `p` (a point on the lane): its own street's level there, or for a
    /// connector the junction's. Never the ground or the nearest deck: a
    /// tunnel's lane under a street stays at the tunnel's level, so a route
    /// drawn through it no longer jumps up to the street over it.
    pub fn lane_height_at(&self, lane: crate::traffic::LaneId, p: Vec2) -> f32 {
        if !self.relief {
            return 0.0;
        }
        match self.traffic.net.lanes.get(lane as usize).map(|l| &l.kind) {
            Some(crate::traffic::LaneKind::Road { segment, .. }) if self.roads.try_segment(*segment).is_some() => {
                let (a, b) = self.roads.segment_points(*segment);
                let (t, _) = crate::geom::project_on_segment(p, a, b);
                self.road_height(*segment, t)
            }
            Some(crate::traffic::LaneKind::Connector { node, .. }) if (node.0 as usize) < self.road_z.len() => self.road_z[node.0 as usize],
            _ => self.surface_height(p),
        }
    }

    /// [r30-junctions] (PT31-31) The height a point of a car's past trail
    /// is drawn at: in a tunnel, the road height of the nearest tunnel piece
    /// (never the street over it); elsewhere the top surface, as before.
    pub fn trail_height_at(&self, p: Vec2, tunnel: bool) -> f32 {
        if !self.relief {
            return 0.0;
        }
        if tunnel {
            let mut best: Option<(f32, f32)> = None;
            for sid in self.roads.segments_near(p, 12.0) {
                let seg = self.roads.segment(sid);
                if !seg.tunnel || !seg.is_street() {
                    continue;
                }
                let (a, b) = self.roads.segment_points(sid);
                let (t, q) = crate::geom::project_on_segment(p, a, b);
                let d = q.distance(p);
                if d <= seg.half_width() + 4.0 && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, self.road_height(sid, t)));
                }
            }
            if let Some((_, h)) = best {
                return h;
            }
        }
        self.surface_height(p)
    }

    /// [r30-junctions] (PT31-33) Built lots standing under the water beside
    /// them: water within reach of the lot (`Landscape::water_distance`)
    /// and the ground as built under it (the ground grid, not the pad it
    /// was asked for) below the water's surface, so the river is drawn
    /// over it. None should be; a dock's yard, levelled at the waterside on
    /// purpose, is left out. It measures what was built, so it does not
    /// hold by construction of the pad rule (`landscape::lot_pads`).
    pub fn lots_under_water(&self) -> Vec<LotId> {
        if self.landscape.is_flat() {
            return Vec::new();
        }
        let docks: std::collections::HashSet<LotId> = self.ports.ports.values().filter_map(|p| p.lot).collect();
        self.lots.iter().filter(|(id, l)| l.building.is_some() && !docks.contains(id) && self.lot_under_water(l)).map(|(id, _)| id).collect()
    }

    /// [r30-junctions] `lots_under_water` for one lot: the river or sea
    /// within 20 m of it, and the built ground at its middle or part way in
    /// from any corner under the water's surface, on dry land (a point over
    /// the river itself, where a lot's outline reaches into it, is the
    /// river bed, not the lot dug under the water) and off the street's own
    /// corridor (a big lot's outline running along a sunken street: that
    /// ground is the street's cutting).
    pub fn lot_under_water(&self, l: &crate::zoning::Lot) -> bool {
        let reach = l.polygon.iter().map(|p| p.distance(l.center)).fold(0.0f32, f32::max) + 20.0;
        if self.landscape.water_distance(l.center) > reach {
            return false;
        }
        let on_street = |p: Vec2| {
            self.roads.segments_near(p, 25.0).into_iter().any(|sid| {
                let seg = self.roads.segment(sid);
                let (a, b) = self.roads.segment_points(sid);
                seg.is_street() && crate::geom::project_on_segment(p, a, b).1.distance(p) < seg.corridor_half_width() + 2.0
            })
        };
        l.polygon.iter().map(|p| p.lerp(l.center, 0.25)).chain(std::iter::once(l.center)).any(|p| !self.landscape.is_water(p) && self.ground_height(p) < crate::landscape::WATER_LEVEL - 0.05 && !on_street(p))
    }

    /// The pad a lot is levelled to.
    pub fn lot_pad(&self, lot: LotId) -> f32 {
        if let Some(&h) = self.ground.pads.get(&lot) {
            return h;
        }
        self.lots.get(lot).map_or(0.0, |l| crate::landscape::lot_pad(&self.roads, &self.road_z, &self.road_inner, l, &self.landscape))
    }
}

/// [r22-hills] How far a hairpin's bend may be cut into the hill or built
/// out over it (a bench), m: under `STREET_EARTHWORK_MAX`, which the
/// network eases a town street's nodes within.
pub const BENCH_EARTHWORK: f32 = 4.5;

/// [r22-hills] A leg this short or shorter is judged by the grade the
/// network eases it to (`benched_climb`), not the land's climb under it.
pub const BENCH_LEG: f32 = 40.0;

/// [r33-edit] What grading the ground takes besides the roads and lots:
/// the lots levelled last (the city's own) and the pads set outright.
pub(in crate::world) struct GroundJob {
    locked: Vec<LotId>,
    pad_at: HashMap<LotId, f32>,
    /// The lots graded as one (`World::gardens`).
    pub gardens: Vec<crate::landscape::Garden>,
    half: f32,
    /// Graded whole (tests and probes: `roads::set_full_rebuild`, read on
    /// the thread that asked).
    whole: bool,
}

/// [r33-edit] `World::ground_for` on the fields it reads, so the ground can
/// be graded on a thread beside work on the rest of the world.
pub(in crate::world) fn ground_of(job: &GroundJob, prev: &crate::landscape::Ground, land: &crate::versioned::Versioned<crate::landscape::Landscape>, roads: &RoadNetwork, road_z: &[f32], road_inner: &[Vec<(f32, f32)>], lots: &SlotMap<LotId, Lot>) -> crate::landscape::Ground {
    // [r33-edit] (Step 6.3) Regraded only where its inputs changed.
    crate::landscape::Ground::build_from(Some(prev).filter(|_| !job.whole), land.version(), land, roads, road_z, road_inner, lots, job.half, &job.locked, &job.pad_at, &job.gardens)
}
