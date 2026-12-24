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

/// [`retaining_walls`] with a probe at `world`'s ground that others share.
pub fn retaining_walls_with(world: &World, palette: &Palette, probe: &crate::lot_ground::TerrainProbe) -> (MeshData, MeshData) {
    const THICK: f32 = 0.35;
    const COPING: f32 = 0.12;
    const FOOTING: f32 = 0.3;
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
    for r in crate::lot_ground::standing_walls(world) {
        let (a, b) = (r.a, r.b);
        let drawn: Vec<f32> = probe.breaks(a, b).into_iter().map(|t| probe.height(a.lerp(b, t))).collect();
        let (g_lo, g_hi) = drawn.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &g| (lo.min(g), hi.max(g)));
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
        if r.holds_back {
            // [r4-hillside] The hill held back above a terrace cut into the
            // slope: the face looks into the lot from its pad up to the
            // hill behind, a coping on top and buttresses every 4 m.
            let into = glam::Vec3::new(r.inward.x, 0.0, r.inward.y);
            let (ba, bb) = (a - r.inward * THICK, b - r.inward * THICK);
            // A level top (the highest of its ends and the ground behind it):
            // a wall's top running from end to end of each short edge piece
            // rose and fell in spikes along a terrace's back.
            let level = r.foot_a.max(r.foot_b).max(g_hi) + COPING;
            let (ta, tb) = (level, level);
            let base = r.top - FOOTING;
            walls.quad_facing([v(a, base), v(b, base), v(b, tb), v(a, ta)], into, concrete);
            walls.quad_facing([v(a, ta), v(b, tb), v(bb, tb), v(ba, ta)], glam::Vec3::Y, concrete);
            // [r45-homes] The hill can end before the lot does, or lie lower than
            // the wall's level top: there its back shows.
            if g_lo < level - COPING - 0.2 {
                let foot = g_lo.min(base) - FOOTING;
                walls.quad_facing([v(ba, foot), v(bb, foot), v(bb, tb), v(ba, ta)], -into, concrete);
                ends(&mut walls, [a, b], [foot; 2], level, -r.inward * THICK);
            }
            let len = a.distance(b);
            let d = along;
            let n = (len / 4.0).floor() as i32;
            for k in 1..n {
                let p = a + d * (k as f32 * len / n as f32);
                let h = r.foot_a + (r.foot_b - r.foot_a) * (k as f32 / n as f32) - r.top;
                if h < 1.5 {
                    continue;
                }
                let c = p + r.inward * 0.25;
                walls.boxed(glam::Vec3::new(c.x, r.top + h * 0.45, c.y), glam::Vec3::new(0.45, h * 0.9, 0.5), d.y.atan2(d.x), concrete);
            }
            if !capped.contains(&r.lot) {
                capped.push(r.lot);
                cap_lot(&mut caps, world, r.lot, r.top, ground);
            }
            continue;
        }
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
