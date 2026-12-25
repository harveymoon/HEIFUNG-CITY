//! Retaining walls along cuttings and embankments.

use super::*;

// ── retaining walls ─────────────────────────────────────────────────────────

/// [review] Where a corner lot levelled to its front street stands over a
/// lower side street (`nd_sim::landscape::Retaining`): a board-formed
/// concrete wall along the lot's edge, its outer face on the edge, from
/// below the side street's pavement up to a coping just over the pad; and
/// the lot's ground as one level cap at the pad (the coarse terrain mesh
/// dips toward the street behind the wall, held under it). Absolute
/// heights: drawn as is, not lifted. Returns (walls, caps).
/// [r4-hillside] A terrace's wall this high over the drop is drawn as a
/// podium (piers and dark bays) rather than a blank wall.
pub const PODIUM_FROM: f32 = 3.5;

pub fn retaining_walls(world: &World, palette: &Palette) -> (MeshData, MeshData) {
    retaining_walls_with(world, palette, &crate::lot_ground::TerrainProbe::new(world))
}

const THICK: f32 = 0.35;
const COPING: f32 = 0.12;
const FOOTING: f32 = 0.3;

/// [r45-homes] The top line of a wall along ground whose height is known at
/// `ground` (how far along, how high): straight stretches, as level as may be,
/// nowhere under the ground and at most `OVER` above it, so that there are few
/// bends. As (how far along, how high), both ends included; a step up or down
/// in the ground is one in the wall.
pub(crate) fn coping_line(ground: &[(f32, f32)]) -> Vec<(f32, f32)> {
    const OVER: f32 = 1.2;
    /// Where the line starts, and starts anew after a step.
    const REST: f32 = 0.3;
    let Some(&(s, h)) = ground.first() else { return Vec::new() };
    let mut line = vec![(s, h + REST)];
    let mut k = 0;
    while k + 1 < ground.len() {
        let (s, h) = line[line.len() - 1];
        // How steeply it may run on, narrowed by each point it passes.
        let (mut least, mut most) = (f32::NEG_INFINITY, f32::INFINITY);
        let mut to = k;
        for (j, &(x, g)) in ground.iter().enumerate().skip(k + 1) {
            let run = (x - s).max(1e-3);
            let (lo, hi) = (least.max((g - h) / run), most.min((g + OVER - h) / run));
            if lo > hi {
                break;
            }
            (least, most, to) = (lo, hi, j);
        }
        if to == k {
            k += 1;
            line.push((ground[k].0, ground[k].1 + REST));
        } else {
            k = to;
            line.push((ground[k].0, h + 0.0f32.clamp(least, most) * (ground[k].0 - s).max(1e-3)));
        }
    }
    line
}

/// [r45-homes] The walls that hold the hill back behind one lot, standing end
/// to end: drawn as one, under one top line ([`coping_line`]).
///
/// Each of its pieces used to have a level top of its own at the highest
/// ground along it: a row of slabs like dominoes, with slits between them
/// where the outline has an edge too short for a wall.
struct HeldHill<'a> {
    probe: &'a crate::lot_ground::TerrainProbe<'a>,
    lot: nd_sim::LotId,
    /// From, to, into the lot, the lot's floor, how far along it starts.
    pieces: Vec<(Vec2, Vec2, Vec2, f32, f32)>,
}

impl<'a> HeldHill<'a> {
    /// Pieces of wall no farther apart than this are one wall.
    const JOIN: f32 = 1.6;

    /// All of `walls` that hold the hill back, in the order along their lots.
    fn all(probe: &'a crate::lot_ground::TerrainProbe<'a>, walls: impl Iterator<Item = &'a nd_sim::landscape::Retaining>) -> Vec<Self> {
        let mut runs: Vec<Vec<&nd_sim::landscape::Retaining>> = Vec::new();
        let joined = |u: &nd_sim::landscape::Retaining, v: &nd_sim::landscape::Retaining| u.lot == v.lot && u.b.distance(v.a) < Self::JOIN;
        for r in walls.filter(|r| r.holds_back) {
            match runs.last_mut() {
                Some(run) if joined(run[run.len() - 1], r) => run.push(r),
                _ => runs.push(vec![r]),
            }
        }
        // The last run of a lot goes on into its first around the outline's start.
        let mut k = 0;
        while k < runs.len() {
            let lot = runs[k][0].lot;
            let end = (k..runs.len()).take_while(|&i| runs[i][0].lot == lot).last().unwrap_or(k);
            if end > k && joined(runs[end][runs[end].len() - 1], runs[k][0]) {
                let first = std::mem::take(&mut runs[k]);
                runs[end].extend(first);
            }
            k = end + 1;
        }
        runs.iter().filter(|run| !run.is_empty()).map(|run| Self::of(probe, run)).collect()
    }

    fn of(probe: &'a crate::lot_ground::TerrainProbe<'a>, run: &[&nd_sim::landscape::Retaining]) -> Self {
        let mut pieces: Vec<(Vec2, Vec2, Vec2, f32, f32)> = Vec::new();
        let mut far = 0.0;
        for r in run {
            if let Some(&(_, end, into, floor, _)) = pieces.last().filter(|p| p.1.distance(r.a) > 0.01) {
                // Across the short edge between two: a hair in front of the side
                // drawn there (`lot_ground`).
                let d = (r.a - end).normalize_or_zero();
                let into = if d.perp().dot(into + r.inward) < 0.0 { -d.perp() } else { d.perp() };
                let hair = into * 0.02;
                pieces.push((end + hair, r.a + hair, into, floor.min(r.top), far));
                far += end.distance(r.a);
            }
            pieces.push((r.a, r.b, r.inward, r.top, far));
            far += r.a.distance(r.b);
        }
        Self { probe, lot: run[0].lot, pieces }
    }

    /// The highest and the lowest it has behind it at `p` on its face: the
    /// ground, or the floor there where that is cut out.
    fn behind(&self, p: Vec2, into: Vec2) -> (f32, f32) {
        let at = |out: f32| {
            let q = p - into * out;
            self.probe.lot_floor_at(q, Some(self.lot)).or_else(|| self.probe.way_floor_at(q)).unwrap_or_else(|| self.probe.height(q))
        };
        let (face, back) = (at(0.02), at(THICK + 0.05));
        (face.max(back), face.min(back))
    }

    /// How high it has to stand all along (wherever the ground behind it
    /// bends, and on both sides of where it steps), and the lowest ground
    /// behind each of its pieces.
    fn ground(&self) -> (Vec<(f32, f32)>, Vec<f32>) {
        const STEP: f32 = 0.5;
        let (mut out, mut lowest) = (Vec::<(f32, f32)>::new(), Vec::new());
        for &(a, b, into, floor, from) in &self.pieces {
            let len = a.distance(b);
            let low = std::cell::Cell::new(floor);
            let at = |t: f32| {
                let (high, least) = self.behind(a.lerp(b, t), into);
                low.set(low.get().min(least));
                (from + t * len, high.max(floor) + COPING)
            };
            let mut ts = self.probe.breaks(a, b);
            // (The ends a hair in: beside a corner lies the ground of the next.)
            let hair = (0.03 / len.max(0.1)).min(0.4);
            ts.iter_mut().for_each(|t| *t = t.clamp(hair, 1.0 - hair));
            for w in ts.windows(2) {
                out.push(at(w[0]));
                let n = ((w[1] - w[0]) * len / 1.0).ceil().max(1.0) as usize;
                for k in 0..n {
                    let (mut u, mut v) = (w[0] + (w[1] - w[0]) * k as f32 / n as f32, w[0] + (w[1] - w[0]) * (k + 1) as f32 / n as f32);
                    let slope = (at(v).1 - at(u).1).abs();
                    if slope < STEP + (v - u) * len {
                        continue;
                    }
                    for _ in 0..10 {
                        let mid = (u + v) * 0.5;
                        *if (at(mid).1 - at(u).1).abs() < slope * 0.5 { &mut u } else { &mut v } = mid;
                    }
                    out.extend([at(u), at(v)]);
                }
            }
            out.push(at(ts[ts.len() - 1]));
            lowest.push(low.get());
        }
        (out, lowest)
    }

    fn draw(&self, walls: &mut MeshData, concrete: [f32; 4]) {
        let v = |p: Vec2, y: f32| glam::Vec3::new(p.x, y, p.y);
        let flat = |d: Vec2| glam::Vec3::new(d.x, 0.0, d.y);
        let (ground, low) = self.ground();
        let line = coping_line(&ground);
        let top = |s: f32| {
            let k = line.partition_point(|&(x, _)| x < s).clamp(1, line.len() - 1);
            let ((s0, h0), (s1, h1)) = (line[k - 1], line[k]);
            h0 + (h1 - h0) * ((s - s0) / (s1 - s0).max(1e-3)).clamp(0.0, 1.0)
        };
        let n = self.pieces.len();
        let round = n > 1 && self.pieces[n - 1].1.distance(self.pieces[0].0) < 0.05;
        // Its back at the ends of piece `k`: in the corners where two backs meet.
        let corner = |u: usize, w: usize| {
            let (o, q) = (-self.pieces[u].2, -self.pieces[w].2);
            let bend = 1.0 + o.dot(q);
            if bend < 0.35 { None } else { Some((o + q) / bend * THICK) }
        };
        for (k, &(a, b, into, floor, from)) in self.pieces.iter().enumerate() {
            let len = a.distance(b);
            let plain = -into * THICK;
            let before = if k > 0 { corner(k - 1, k) } else if round { corner(n - 1, 0) } else { None };
            let after = if k + 1 < n { corner(k, k + 1) } else if round { corner(n - 1, 0) } else { None };
            let (out_a, out_b) = (before.unwrap_or(plain), after.unwrap_or(plain));
            // The hill can lie lower than the lot in places: down to it there.
            let (lowest, base) = (low[k], floor - FOOTING);
            let mut cuts: Vec<f32> = line.iter().map(|&(s, _)| s - from).filter(|s| *s > 0.05 && *s < len - 0.05).collect();
            cuts.insert(0, 0.0);
            cuts.push(len);
            for w in cuts.windows(2) {
                let (p, q) = (a.lerp(b, w[0] / len.max(1e-3)), a.lerp(b, w[1] / len.max(1e-3)));
                // (Read inside the stretch: a step in the line is a step here.)
                let hair = ((w[1] - w[0]) * 0.25).min(0.01);
                let (y0, y1) = (top(from + w[0] + hair), top(from + w[1] - hair));
                let back = |s: f32, at: Vec2| if s <= 0.0 { at + out_a } else if s >= len { at + out_b } else { at + plain };
                let (pb, qb) = (back(w[0], p), back(w[1], q));
                walls.quad_facing([v(p, base), v(q, base), v(q, y1), v(p, y0)], flat(into), concrete);
                walls.quad_facing([v(p, y0), v(q, y1), v(qb, y1), v(pb, y0)], glam::Vec3::Y, concrete);
                walls.quad_facing([v(pb, lowest - FOOTING), v(qb, lowest - FOOTING), v(qb, y1), v(pb, y0)], -flat(into), concrete);
            }
            // Its ends, and its thickness where two pieces meet too sharply.
            let along = flat((b - a).normalize_or_zero());
            for (open, e, s, face) in [(before.is_none(), a, from + 0.01, -along), (after.is_none(), b, from + len - 0.01, along)] {
                if open {
                    walls.quad_facing([v(e, lowest - FOOTING), v(e + plain, lowest - FOOTING), v(e + plain, top(s)), v(e, top(s))], face, concrete);
                }
            }
            // [r4-hillside] Buttresses every 4 m.
            let piers = (len / 4.0).floor() as i32;
            for j in 1..piers {
                let s = len * j as f32 / piers as f32;
                let h = top(from + s) - COPING - floor;
                if h < 1.5 {
                    continue;
                }
                let c = a.lerp(b, s / len) + into * 0.25;
                let d = b - a;
                walls.boxed(glam::Vec3::new(c.x, floor + h * 0.45, c.y), glam::Vec3::new(0.45, h * 0.9, 0.5), d.y.atan2(d.x), concrete);
            }
        }
    }
}

/// [`retaining_walls`] with a probe at `world`'s ground that others share.
pub fn retaining_walls_with(world: &World, palette: &Palette, probe: &crate::lot_ground::TerrainProbe) -> (MeshData, MeshData) {
    let mut walls = MeshData::default();
    let mut caps = MeshData::default();
    let concrete = rgba(mul(palette.concrete(0), 0.95));
    let ground = rgba(mul(palette.ground, 0.9));
    let mut capped: Vec<nd_sim::LotId> = Vec::new();
    let dark = rgba(mul(palette.concrete(0), 0.35));
    // [r15-hillside] The ground as the mesh draws it in front of each wall:
    // the face runs down to it (or the wall up to it), so no gap opens
    // under a wall's straight foot where the coarse cells dip, and no hill
    // stands over a wall's top (the "saw-tooth skirts" under ParkHaus 8).
    for hill in HeldHill::all(probe, crate::lot_ground::standing_walls(world)) {
        hill.draw(&mut walls, concrete);
    }
    for r in crate::lot_ground::standing_walls(world) {
        if r.holds_back {
            if !capped.contains(&r.lot) {
                capped.push(r.lot);
                cap_lot(&mut caps, world, r.lot, r.top, ground);
            }
            continue;
        }
        let (a, b) = (r.a, r.b);
        let drawn: Vec<f32> = probe.breaks(a, b).into_iter().map(|t| probe.height(a.lerp(b, t))).collect();
        let g_lo = drawn.iter().copied().fold(f32::MAX, f32::min);
        // [r45-homes] The mesh is not drawn where the ground in front is cut
        // out, for the lot next door or a way: down to the floor there. (Long
        // strips of sky showed under the walls over a lower lot.)
        let n = (a.distance(b) / 2.0).ceil().max(1.0) as usize;
        let in_front = (0..=n).map(|k| a.lerp(b, k as f32 / n as f32) - r.inward * 0.3);
        let g_lo = in_front.filter_map(|p| probe.lot_floor_at(p, Some(r.lot)).or_else(|| probe.way_floor_at(p))).fold(g_lo, f32::min);
        let v = |p: Vec2, y: f32| glam::Vec3::new(p.x, y, p.y);
        let along = (b - a).normalize_or_zero();
        let along3 = glam::Vec3::new(along.x, 0.0, along.y);
        // The ends, where the wall meets the next lot or the corner.
        let ends = |walls: &mut MeshData, [p, q]: [Vec2; 2], [foot_p, foot_q]: [f32; 2], top: f32, thick: Vec2| {
            for (e, foot, face) in [(p, foot_p, -along3), (q, foot_q, along3)] {
                walls.quad_facing([v(e, foot), v(e + thick, foot), v(e + thick, top), v(e, top)], face, concrete);
            }
        };
        let (ia, ib) = (a + r.inward * THICK, b + r.inward * THICK);
        let top = r.top + COPING;
        let (fa, fb) = ((r.foot_a.min(r.top) - FOOTING).min(g_lo - FOOTING), (r.foot_b.min(r.top) - FOOTING).min(g_lo - FOOTING));
        let out = glam::Vec3::new(-r.inward.x, 0.0, -r.inward.y);
        // The face to the street, the coping, the lip above the pad behind.
        walls.quad_facing([v(a, fa), v(b, fb), v(b, top), v(a, top)], out, concrete);
        walls.quad_facing([v(a, top), v(b, top), v(ib, top), v(ia, top)], glam::Vec3::Y, concrete);
        walls.quad_facing([v(ia, r.top - 0.05), v(ib, r.top - 0.05), v(ib, top), v(ia, top)], -out, concrete);
        ends(&mut walls, [a, b], [fa, fb], top, r.inward * THICK);
        // [r4-hillside] A podium standing high over the drop (Hong Kong's
        // Mid-Levels): piers down its face every 4 m with dark bays between
        // them (the car park and stores under the lot), and a slab edge at
        // the top.
        let drop = r.top - r.foot_a.max(r.foot_b);
        if drop >= PODIUM_FROM {
            let len = a.distance(b);
            let n = (len / 4.0).floor().max(1.0) as i32;
            let o = -r.inward * 0.06;
            for k in 0..n {
                let (f0, f1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                let (p0, p1) = (a.lerp(b, f0 + 0.08 / n as f32 * 4.0), a.lerp(b, f1 - 0.08 / n as f32 * 4.0));
                let (g0, g1) = (fa + (fb - fa) * f0 + FOOTING + 0.4, fa + (fb - fa) * f1 + FOOTING + 0.4);
                let roof = r.top - 0.9;
                if roof - g0.max(g1) < 1.8 {
                    continue;
                }
                walls.quad_facing([v(p0 + o, g0), v(p1 + o, g1), v(p1 + o, roof), v(p0 + o, roof)], out, dark);
            }
            for k in 0..=n {
                let p = a.lerp(b, k as f32 / n as f32) - r.inward * 0.2;
                let g = fa + (fb - fa) * (k as f32 / n as f32);
                walls.boxed(glam::Vec3::new(p.x, (g + r.top) * 0.5, p.y), glam::Vec3::new(0.6, r.top - g, 0.6), along.y.atan2(along.x), concrete);
            }
            let (sa, sb) = (a - r.inward * 0.25, b - r.inward * 0.25);
            walls.quad_facing([v(sa, r.top - 0.7), v(sb, r.top - 0.7), v(sb, top), v(sa, top)], out, concrete);
        }
        if !capped.contains(&r.lot) {
            capped.push(r.lot);
            cap_lot(&mut caps, world, r.lot, r.top, ground);
        }
    }
    (walls, caps)
}

/// The ground of a walled lot as one level cap at its pad (`top`);
/// [r5-hillside] a stepped lot's two parts each at their own pad.
fn cap_lot(caps: &mut MeshData, world: &World, id: nd_sim::LotId, top: f32, ground: [f32; 4]) {
    let Some(lot) = world.lots.get(id) else { return };
    match (world.ground.steps.get(&id), world.ground.pads.get(&id)) {
        (Some(st), Some(&front)) => {
            let near = nd_sim::geom::clip_half_plane(&lot.polygon, st.a, st.back_dir);
            let far = nd_sim::geom::clip_half_plane(&lot.polygon, st.a, -st.back_dir);
            for (poly, z) in [(near, front), (far, st.back)] {
                if poly.len() >= 3 {
                    caps.ground_polygon(&poly, z + 0.01, ground);
                }
            }
        }
        _ => caps.ground_polygon(&lot.polygon, top + 0.01, ground),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: &[(f32, f32)], s: f32) -> f32 {
        let k = line.partition_point(|&(x, _)| x < s).clamp(1, line.len() - 1);
        let ((s0, h0), (s1, h1)) = (line[k - 1], line[k]);
        h0 + (h1 - h0) * ((s - s0) / (s1 - s0).max(1e-3)).clamp(0.0, 1.0)
    }

    /// [r45-homes] A wall's top never lies under the ground it holds back, nor
    /// far over it, and has few bends.
    #[test]
    fn a_walls_top_runs_straight_over_the_ground() {
        // Level ground, humps lower than the play a wall has, and a slope: one line.
        let flat: Vec<(f32, f32)> = (0..12).map(|k| (k as f32 * 4.0, 70.0)).collect();
        assert_eq!(coping_line(&flat).len(), 2);
        assert_eq!(coping_line(&flat)[0].1, coping_line(&flat)[1].1, "level over level ground");
        let humps: Vec<(f32, f32)> = (0..12).map(|k| (k as f32 * 4.0, 70.0 + (k % 2) as f32 * 0.3)).collect();
        assert_eq!(coping_line(&humps).len(), 2);
        let slope: Vec<(f32, f32)> = (0..12).map(|k| (k as f32 * 4.0, 70.0 + k as f32 * 2.0)).collect();
        assert!(coping_line(&slope).len() <= 4, "{:?}", coping_line(&slope));
        // Any ground: covered everywhere, never by much.
        let mut rng = 1u64;
        let mut next = || {
            rng = crate::hash::hash2(rng, 7);
            (rng % 1000) as f32 / 1000.0
        };
        for _ in 0..300 {
            let (mut s, mut h) = (0.0, 50.0);
            let ground: Vec<(f32, f32)> = (0..30)
                .map(|_| {
                    s += 0.2 + next() * 6.0;
                    h += (next() - 0.5) * 5.0;
                    (s, h)
                })
                .collect();
            let line = coping_line(&ground);
            assert!(line[0].0 == ground[0].0 && line[line.len() - 1].0 == ground[29].0);
            for g in &ground {
                let over = at(&line, g.0) - g.1;
                assert!((-1e-2..=1.21).contains(&over), "{over} over the ground at {g:?}: {line:?}");
            }
        }
        // A step in the ground is a step in the wall.
        let step = coping_line(&[(0.0, 70.0), (10.0, 70.0), (10.002, 75.0), (20.0, 75.0)]);
        assert!(at(&step, 9.9) < 71.3 && at(&step, 10.1) >= 75.0, "{step:?}");
    }
}
