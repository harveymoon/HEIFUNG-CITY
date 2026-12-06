//! Heights: water crossings, lot grading, the ground graded round the roads,
//! and how high things stand on it.

use super::*;

/// [stable-parcels] How far a lot's street may move up or down before its
/// pad follows, m.
const PAD_HOLD: f32 = 0.3;
/// [stable-parcels] The same for the ground under the player's buildings.
const CITY_PAD_HOLD: f32 = 1.0;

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
        let flat = self.landscape.is_flat();
        let ids: Vec<(SegmentId, Vec2, Vec2)> = self.roads.alive_segments().map(|(id, _)| (id, self.roads.segment_points(id).0, self.roads.segment_points(id).1)).collect();
        for (id, a, b) in ids {
            let wet = !flat && [0.25, 0.5, 0.75].iter().filter(|&&t| self.landscape.is_water(a.lerp(b, t))).count() >= 2;
            let seg = self.roads.segment(id);
            let (la, lb) = (self.roads.node(seg.a).level, self.roads.node(seg.b).level);
            let viaduct = la.max(lb) >= crate::roads::VIADUCT_LEVEL;
            // Under the water a tunnel is still a tunnel.
            let tunnel = la.max(lb) <= crate::roads::TUNNEL_LEVEL;
            let s = &mut self.roads.segments[id.0 as usize];
            s.bridge = (wet && !tunnel) || viaduct;
            s.viaduct = viaduct && !wet;
            s.tunnel = tunnel;
        }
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
                (s.a.0 as usize, s.b.0 as usize, a.distance(b), segment_grade(roads, s))
            })
            .collect();
        let crossings = roads.grade_crossings();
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
        self.road_z = z;
        self.road_inner = inner_heights(&self.landscape, &self.roads, &self.road_z, floor, &crossings);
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
        let built = crate::prof!("gb.build", crate::landscape::Ground::build_with(&self.landscape, &self.roads, &self.road_z, &self.road_inner, &self.lots, self.ground_half(), &locked, &pad_at));
        crate::prof!("gb.set", self.ground.set(built));
        // [attractions] A pleasure pier's deck is walked on over the water.
        self.add_pier_decks();
    }

    /// Legs (by their first point) of a road drawn along `points` at
    /// `levels` that rise or fall faster than its grade, counting only legs
    /// with an end off the ground (the land's own slopes are eased as ever).
    pub fn steep_legs(&self, points: &[Vec2], levels: &[f32], kind: RoadKind) -> Vec<usize> {
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
        let grade = way_grade(kind);
        (0..points.len().saturating_sub(1))
            .filter(|&i| {
                let len = points[i].distance(points[i + 1]);
                len >= 0.5 && (lv(i) != 0.0 || lv(i + 1) != 0.0) && (z(i + 1) - z(i)).abs() / len > grade + 1e-3
            })
            .collect()
    }

    /// Where the drawn road (`points` with a level each, of `kind`) would be
    /// steeper than its grade allows, or cross another way at an awkward
    /// height: one warning per problem, for the Road tool and the API.
    /// Steep legs are still built: the end on the ground is raised (or
    /// lowered) until the grade holds, which takes ground beside it.
    /// [pt-visual] See `TERRAIN_FIT_WARN`.
    pub fn road_grade_warnings(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Vec<String> {
        let mut out = Vec::new();
        if points.len() < 2 {
            return out;
        }
        // [r4-ramp] Judged as the network lays it: an end on a road at
        // that road's height (a ramp from a viaduct to a street climbs the
        // deck's height, whatever level its end was drawn at).
        let (points, levels) = self.roads.as_built(points, levels, kind);
        let (points, levels) = (&points[..], &levels[..]);
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
        let grade = way_grade(kind);
        for i in self.steep_legs(points, levels, kind) {
            let len = points[i].distance(points[i + 1]);
            let g = (z(i + 1) - z(i)).abs() / len;
            let rise = (z(i + 1) - z(i)).abs();
            let need = rise / grade;
            // [r4-ramp] How long a ramp the height wants at the grade.
            out.push(format!(
                "too steep between points {} and {}: {:.0}% over {:.0} m (at most {:.0}%): a ramp needs {:.0} m for {:.0} m at {:.0}%",
                i + 1,
                i + 2,
                g * 100.0,
                len,
                grade * 100.0,
                need,
                rise,
                grade * 100.0
            ));
        }
        // [pt-visual] Fitting the land (F31): an at-grade leg over ground
        // that climbs or falls far faster than the grade will be cut deep
        // into the hill or stand high on a fill; a motorway turning sharply
        // makes the strange corners an interchange should not have.
        let highway = crate::roads::is_highway_spec(kind, lanes_fwd, lanes_bwd);
        if !land.is_flat() && kind != RoadKind::Path {
            for i in 0..points.len() - 1 {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let e = self.leg_earthwork(points[i], points[i + 1], z(i), z(i + 1), kind, lanes_fwd, lanes_bwd);
                if e.abs() >= TERRAIN_FIT_WARN && e.abs() < TERRAIN_REFUSE {
                    out.push(format!(
                        "between points {} and {} it {} up to {:.0} m: it will run in a walled {}; follow the slope, or use a {} there",
                        i + 1,
                        i + 2,
                        if e > 0.0 { "cuts into the land" } else { "stands above the land" },
                        e.abs(),
                        if e > 0.0 { "cutting" } else { "fill" },
                        if e > 0.0 { "tunnel" } else if highway { "viaduct" } else { "bridge" },
                    ));
                }
            }
        }
        // [r4-hillside] Land steeper than the way's kind takes: said with
        // what to do (a zig-zag, a stair street) rather than left to show
        // as cuttings and fills.
        if !land.is_flat() && kind != RoadKind::Rail {
            let limit = land_grade(kind, lanes_fwd, lanes_bwd);
            let eased = self.eased_profile(points, levels, kind, lanes_fwd, lanes_bwd);
            for i in 0..points.len() - 1 {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let g = self.land_climb(points[i], points[i + 1]);
                // [r22-hills] A hairpin's short bend eased onto a bench within the grade.
                if g > limit + 0.005 && self.benched_climb(points, eased.as_deref(), i, kind, lanes_fwd, lanes_bwd).is_none() {
                    let what = land_grade_label(kind, lanes_fwd, lanes_bwd);
                    let tail = match kind {
                        RoadKind::Path => "it will run on a bench cut into the slope; zig-zag up it (the Road pane's way up)".to_string(),
                        _ if limit < LOCAL_STREET_GRADE => format!("it will be eased onto cuttings and fills; zig-zag up the slope (the Road pane's way up), or use a local street (to {:.0}%)", LOCAL_STREET_GRADE * 100.0),
                        _ => "it will be eased onto cuttings and fills; zig-zag up the slope (the Road pane's way up), or make it a stair street: a path, which climbs in flights of steps and fronts homes".to_string(),
                    };
                    out.push(format!("between points {} and {} the land climbs {:.0}%: steeper than {what} takes ({:.0}% at most); {tail}", i + 1, i + 2, g * 100.0, limit * 100.0));
                }
            }
        }
        if highway || kind == RoadKind::Rail {
            for i in 1..points.len().saturating_sub(1) {
                let (u, v) = ((points[i] - points[i - 1]).normalize_or_zero(), (points[i + 1] - points[i]).normalize_or_zero());
                let turn = u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
                if turn > SHARP_TURN_WARN {
                    out.push(format!("turns {turn:.0}° at point {}: a {} wants a curve (C) or gentler bends (at most {SHARP_TURN_WARN:.0}° per point)", i + 1, if highway { "highway" } else { "railway" }));
                }
            }
        }
        // Crossings at a height that is neither a junction nor a flyover.
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let (p0, p1) = self.roads.segment_points(sid);
                let Some((t, u)) = crate::roads::segment_intersection(a, b, p0, p1) else { continue };
                let s = self.roads.segment(sid);
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                let theirs = self.roads.segment_level(sid, u);
                let gap = (mine - theirs).abs();
                // Off-grade railway crossings are refused: said once below.
                if rail_crossing_refusal(kind, s.kind, highway, mine, s.is_highway(), theirs).is_some() {
                    continue;
                } else if !crate::roads::grade_separated(highway, mine, s.is_highway(), theirs) && gap >= 1.0 {
                    out.push(format!("meets a road {gap:.0} m below or above it at grade: raise or lower it {:.1} m more to pass over or under ({UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)", UNDERPASS_CLEARANCE - gap, crate::landscape::HEADROOM));
                } else if crate::roads::grade_separated(highway, mine, s.is_highway(), theirs) && gap > 0.0 && gap < UNDERPASS_CLEARANCE && (mine != 0.0 && theirs != 0.0) {
                    out.push(format!("only {gap:.1} m clear of the road it crosses (needs {UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)", crate::landscape::HEADROOM));
                }
            }
        }
        out.extend(self.road_refusal(points, levels, kind, lanes_fwd, lanes_bwd));
        out.dedup();
        out
    }

    /// Why a road drawn along `points` at `levels` cannot be built, if it
    /// cannot: it meets the railway at a height that is neither at grade
    /// nor clear of it. Such a crossing used to be built as a level
    /// crossing at the road's height: the junction node took the road's
    /// level, so a portal ramp halfway down to a tunnel dragged the track
    /// down into its cutting (and a ramp up to a viaduct hoisted it).
    /// The Road tool and the API refuse it instead, saying what would work.
    pub fn road_refusal(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<String> {
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let highway = crate::roads::is_highway_spec(kind, lanes_fwd, lanes_bwd);
        // [pt-visual] F31: an at-grade way that would carve the land deeper
        // than `TERRAIN_REFUSE` (or pile it that high) is not built: it
        // reshaped whole hillsides. A tunnel, a viaduct or a route along
        // the slope is asked for instead.
        let land = &self.landscape;
        if !land.is_flat() && kind != RoadKind::Path {
            let floor = crate::landscape::BANK_HEIGHT;
            let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
            for i in 0..points.len().saturating_sub(1) {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let e = self.leg_earthwork(points[i], points[i + 1], z(i), z(i + 1), kind, lanes_fwd, lanes_bwd);
                if e.abs() >= TERRAIN_REFUSE {
                    return Some(format!(
                        "between points {} and {} the land {} {:.0} m: too much to {} at grade (at most {TERRAIN_REFUSE:.0} m); follow the slope, or raise or lower the road there ({})",
                        i + 1,
                        i + 2,
                        if e > 0.0 { "rises above it by" } else { "falls below it by" },
                        e.abs(),
                        if e > 0.0 { "cut" } else { "fill" },
                        if e > 0.0 { "a tunnel" } else { "a viaduct or a bridge" },
                    ));
                }
            }
        }
        for i in 0..points.len().saturating_sub(1) {
            let (a, b) = (points[i], points[i + 1]);
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let (p0, p1) = self.roads.segment_points(sid);
                // Closed: the track's height samples are vertices, and a
                // crossing exactly at one is still a crossing.
                let Some((t, u)) = crate::roads::segment_intersection_closed(a, b, p0, p1, 1e-3) else { continue };
                let s = self.roads.segment(sid);
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                if let Some(why) = rail_crossing_refusal(kind, s.kind, highway, mine, s.is_highway(), self.roads.segment_level(sid, u)) {
                    return Some(why);
                }
            }
        }
        self.crossing_refusal(points, levels, kind, lanes_fwd, lanes_bwd, &[])
    }

    /// [r1-roads] (K1, K12) Why a way drawn along `points` at `levels`
    /// cannot cross the ways already built, if it cannot: where it crosses
    /// one at a height that is neither a junction nor clear of it. A way
    /// drawn a few metres off the other's level (a path raised 2 m over a
    /// path or a street) used to meet it at a junction at its own level,
    /// so the junction node lifted the way under it up to the deck (or
    /// dragged a deck down to the street); and a raised way over the
    /// highway (which meets nothing) stood at its drawn height, its deck
    /// through the lorries. Both need `GRADE_SEPARATION` of headroom, or
    /// the same level to meet. Crossings at the way's own ends are where
    /// it lands (it comes up or down to what it is dropped on) and are not
    /// counted, nor ways the railway refusal covers. `replaced`: polylines
    /// of roads being replaced (the Edit tool's road as it was), whose
    /// pieces are left out.
    pub fn crossing_refusal(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, replaced: &[Vec<Vec2>]) -> Option<String> {
        if points.len() < 2 {
            return None;
        }
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let class = crate::roads::WayClass::laying(kind, lanes_fwd, lanes_bwd, false);
        let (first, last) = (points[0], points[points.len() - 1]);
        let is_replaced = |sid: SegmentId| {
            let (p0, p1) = self.roads.segment_points(sid);
            replaced.iter().any(|r| crate::geom::distance_to_polyline(p0, r) < 1.0 && crate::geom::distance_to_polyline(p1, r) < 1.0)
        };
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            // (K1) A node the way passes within snapping distance of is
            // joined too (`add_segment_between`): one of a shallow tunnel's
            // portal ramp, 4 m down, was pulled up to the path drawn over it.
            if kind != RoadKind::Rail && a.distance(b) > crate::roads::SNAP_RADIUS * 2.0 {
                let pad = Vec2::splat(crate::roads::SNAP_RADIUS);
                for sid in self.roads.segments_in_box(a.min(b) - pad, a.max(b) + pad) {
                    for n in [self.roads.segment(sid).a, self.roads.segment(sid).b] {
                        let node = self.roads.node(n);
                        let (t, q) = crate::geom::project_on_segment(node.pos, a, b);
                        let reach = crate::roads::END_SNAP_RADIUS + 2.0;
                        // Right on the line it is a crossing (said below).
                        if q.distance(node.pos) > crate::roads::SNAP_RADIUS || q.distance(node.pos) < 0.5 || q.distance(first) < reach || q.distance(last) < reach || is_replaced(sid) || self.roads.segment(sid).is_rail() {
                            continue;
                        }
                        let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                        let gap = mine - node.level;
                        let meets = node.segments.iter().filter_map(|&o| self.roads.try_segment(o)).any(|o| !crate::roads::separated(class, mine, o.class(), node.level));
                        if meets && gap.abs() >= CROSSING_LEVEL_SLACK && (mine != 0.0 || node.level != 0.0) {
                            let name = self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| if self.roads.segment(sid).kind == RoadKind::Path { "a path".to_string() } else { "a road".to_string() });
                            return Some(format!(
                                "it passes {:.1} m {} a junction of {name} at ({:.0}, {:.0}) close beside it: too close to pass {} it, too far off to meet it there. Keep {:.0} m or more off that point, take it {:.1} m further {}, or bring it to {name}'s level to join it",
                                gap.abs(),
                                if gap >= 0.0 { "above" } else { "below" },
                                node.pos.x,
                                node.pos.y,
                                if gap >= 0.0 { "over" } else { "under" },
                                crate::roads::SNAP_RADIUS,
                                UNDERPASS_CLEARANCE - gap.abs(),
                                if gap >= 0.0 { "up" } else { "down" },
                            ));
                        }
                    }
                }
            }
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let s = self.roads.segment(sid);
                if s.is_rail() || kind == RoadKind::Rail {
                    continue;
                }
                let (p0, p1) = self.roads.segment_points(sid);
                let Some((t, u)) = crate::roads::segment_intersection_closed(a, b, p0, p1, 1e-3) else { continue };
                let at = a.lerp(b, t);
                let reach = crate::roads::END_SNAP_RADIUS + s.half_width();
                if at.distance(first) < reach || at.distance(last) < reach || is_replaced(sid) {
                    continue;
                }
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                let theirs = self.roads.segment_level(sid, u);
                let gap = mine - theirs;
                let name = self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| if s.kind == RoadKind::Path { "a path".to_string() } else { "a road".to_string() });
                let (way, raise, pass) = if gap >= 0.0 { ("above", true, "over") } else { ("below", false, "under") };
                if !crate::roads::separated(class, mine, s.class(), theirs) {
                    // They would meet: only at about the same level.
                    if gap.abs() >= CROSSING_LEVEL_SLACK && (mine != 0.0 || theirs != 0.0) {
                        return Some(format!(
                            "it crosses {name} {:.1} m {way} it at ({:.0}, {:.0}): too close to pass {pass} it, too far off to meet it at a junction. {} it {:.1} m more there (ways need {:.2} m between them to pass: the deck and {:.0} m of headroom), or bring it to {name}'s level to join it",
                            gap.abs(),
                            at.x,
                            at.y,
                            if raise { "Raise" } else { "Lower" },
                            UNDERPASS_CLEARANCE - gap.abs(),
                            UNDERPASS_CLEARANCE,
                            crate::landscape::HEADROOM,
                        ));
                    }
                    continue;
                }
                // They pass one over the other: the upper one must clear the
                // lower, unless it is at grade (then the sim lifts it).
                // Over a way standing on a fill or lifted over another (the
                // highway's embankment), by how high it really stands.
                let clear = if raise && self.relief && !self.road_z.is_empty() {
                    let natural = self.landscape.height(at).max(if self.landscape.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT });
                    mine - (self.road_height(sid, u) - natural).max(theirs)
                } else {
                    gap.abs()
                };
                let upper_fixed = if raise { mine != 0.0 } else { theirs != 0.0 };
                if upper_fixed && clear < UNDERPASS_CLEARANCE - 0.01 {
                    let gap = clear.max(0.0);
                    return Some(format!(
                        "it passes only {:.1} m {way} {name} at ({:.0}, {:.0}), which it cannot meet: {} it {:.1} m more there to clear it ({UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)",
                        gap.abs(),
                        at.x,
                        at.y,
                        if raise { "raise" } else { "lower" },
                        UNDERPASS_CLEARANCE - gap.abs(),
                        crate::landscape::HEADROOM,
                    ));
                }
            }
        }
        None
    }

    /// [pt-visual] How deep an at-grade leg from `a` (height `za`) to `b`
    /// (`zb`) would cut into the land (positive) or stand on a fill above
    /// it (negative), at its worst: sampled every 8 m against the road the
    /// sim would build. A highway, a railway or a slip road runs straight
    /// between its ends' heights; a street follows the land within its
    /// grade from either end (as `inner_heights` lays it).
    pub fn leg_earthwork(&self, a: Vec2, b: Vec2, za: f32, zb: f32, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> f32 {
        let highway = crate::roads::is_highway_spec(kind, lanes_fwd, lanes_bwd);
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let len = a.distance(b);
        if len < 1.0 {
            return 0.0;
        }
        // [r4-hillside] A town street follows the land at its own grade.
        let grade = land_grade(kind, lanes_fwd, lanes_bwd);
        let straight = highway || kind == RoadKind::Rail;
        let n = (len / 8.0).ceil().max(1.0) as usize;
        let mut worst = 0.0f32;
        for k in 1..n {
            let t = k as f32 / n as f32;
            let p = a.lerp(b, t);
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
    pub fn eased_profile(&self, points: &[Vec2], levels: &[f32], kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<Vec<f32>> {
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let n = points.len();
        if n == 0 {
            return Some(Vec::new());
        }
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let nat: Vec<f32> = points.iter().map(|p| land.height(*p).max(floor)).collect();
        let grade = land_grade(kind, lanes_fwd, lanes_bwd);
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
    pub fn benched_climb(&self, points: &[Vec2], z: Option<&[f32]>, i: usize, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<f32> {
        let z = z?;
        let len = points[i].distance(points[i + 1]);
        if !(1.0..=BENCH_LEG).contains(&len) || z.len() != points.len() {
            return None;
        }
        let g = (z[i + 1] - z[i]).abs() / len;
        let ok = g <= land_grade(kind, lanes_fwd, lanes_bwd) + 0.005 && self.leg_earthwork(points[i], points[i + 1], z[i], z[i + 1], kind, lanes_fwd, lanes_bwd).abs() < TERRAIN_FIT_WARN;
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
    pub fn switchback(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<Vec<Vec2>> {
        match self.hill_route(a, b, kind, lanes_fwd, lanes_bwd) {
            Some(Ok(r)) => Some(r.points),
            _ => self.fixed_switchback(a, b, kind, lanes_fwd, lanes_bwd),
        }
    }

    /// [r4-hillside] The fixed zig-zag: a straight two-point leg at most
    /// 3 hairpin widths wide and 16 legs, every leg within the grade.
    pub fn fixed_switchback(&self, a: Vec2, b: Vec2, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> Option<Vec<Vec2>> {
        let land = &self.landscape;
        if land.is_flat() || kind == RoadKind::Rail {
            return None;
        }
        let floor = crate::landscape::BANK_HEIGHT;
        let grade = land_grade(kind, lanes_fwd, lanes_bwd) * 0.85;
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
        let hw = crate::roads::half_width_spec(kind, lanes_fwd, lanes_bwd);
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
        let mut best: Option<(f32, f32)> = None;
        for k in (lo..=hi.max(lo)).rev() {
            let Some(&lane) = car.route.get(k) else { continue };
            let seg = segment_of(lane).or_else(|| lanes.get(lane as usize).and_then(|l| l.next.first().copied()).and_then(segment_of));
            let Some((sid, s)) = seg.and_then(|sid| self.roads.try_segment(sid).map(|s| (sid, s))) else { continue };
            let (a, b) = self.roads.segment_points(sid);
            let (t, q) = crate::geom::project_on_segment(p, a, b);
            let d = q.distance(p);
            if d <= s.half_width() + 8.0 && best.is_none_or(|(bd, _)| d < bd - 0.01) {
                best = Some((d, self.road_height(sid, t)));
            }
        }
        if let Some((_, h)) = best {
            return h;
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

/// [pt-visual] Metres of cut or fill on an at-grade leg (`leg_earthwork`)
/// from which the Road tool says the land does not suit it.
pub const TERRAIN_FIT_WARN: f32 = 6.0;
/// [pt-visual] Metres of cut or fill on an at-grade leg from which the
/// Road tool refuses it (`road_refusal`).
pub const TERRAIN_REFUSE: f32 = 15.0;

/// [r22-hills] How far a hairpin's bend may be cut into the hill or built
/// out over it (a bench), m: under `STREET_EARTHWORK_MAX`, which the
/// network eases a town street's nodes within.
pub const BENCH_EARTHWORK: f32 = 4.5;

/// [r22-hills] A leg this short or shorter is judged by the grade the
/// network eases it to (`benched_climb`), not the land's climb under it.
pub const BENCH_LEG: f32 = 40.0;
/// [r1-roads] Metres two ways may differ in level where they cross and
/// still meet at a junction (`crossing_refusal`): the junction is laid at
/// one level, so a way drawn further off it would be bent to meet it.
pub const CROSSING_LEVEL_SLACK: f32 = 1.0;
/// [pt-visual] Degrees a highway or railway may turn at one drawn point
/// before the Road tool calls it a sharp corner.
pub const SHARP_TURN_WARN: f32 = 35.0;
