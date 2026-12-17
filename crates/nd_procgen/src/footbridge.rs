//! [tools] Footbridges over the street (`nd_sim::walk::Footbridge`): a
//! walkway deck on two columns at `level` above the pavement, glass
//! balustrades with steel rails and a neon strip along each edge, and a
//! flight of stairs from each end down to the pavement, with stringers and
//! a handrail. Built from the walk graph, so what walkers climb is what is
//! drawn.

use crate::color::{mul, rgba};
use crate::palette::Palette;
use crate::surface::{Geometry, Surface};
use glam::{Vec2, Vec3};
use nd_sim::walk::{Stair, StairKind};
use nd_sim::World;

/// Rise of one step, metres (about: a flight takes a whole number of
/// steps). [r19-photo] Was 0.3 m, half again a real riser.
const STEP_RISE: f32 = 0.175;
/// Depth of the walkway deck.
const DECK_DEPTH: f32 = 0.45;
/// Balustrade height.
const RAIL: f32 = 1.1;

/// Every footbridge of the walk graph.
pub fn footbridges(world: &World, palette: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let concrete = mul(palette.concrete(0), 0.9);
    // [r39-people] What a top or a foot stands on (`World::node_base`, as the
    // walkers on it): a bridge under a viaduct was built up on the viaduct.
    let ground = |p: Vec2| world.node_base(p);
    let below = |q: Vec2, node: Vec2| world.surface_height_near(q, ground(node));
    // [walk-crossings] The walkways: each run of decks joined end to end
    // (footbridges round a junction and the corner decks between them) is
    // one walkway, drawn along its line with mitred corners, so the ring
    // reads as one continuous deck with unbroken rails (G14) rather than
    // slabs crossing at every corner.
    let mut run_z: std::collections::HashMap<(u32, u32), f32> = std::collections::HashMap::new();
    let heads = stair_heads(world);
    for (pts, closed) in deck_runs(world) {
        let w = nd_sim::junctions::FOOTBRIDGE_WIDTH;
        let z = pts.iter().map(|&p| ground(p)).fold(f32::MIN, f32::max) + nd_sim::junctions::FOOTBRIDGE_LEVEL;
        walkway(&mut g, &pts, closed, z, w, palette, &heads);
        for p in &pts {
            run_z.insert((p.x.to_bits(), p.y.to_bits()), z);
        }
    }
    for fb in &world.walk.footbridges {
        let w = fb.width;
        let [t0, t1] = fb.top;
        // The stairs climb to the deck of the walkway the bridge is part of.
        let z = [t0, t1].iter().filter_map(|p| run_z.get(&(p.x.to_bits(), p.y.to_bits())).copied()).fold(ground(t0).max(ground(t1)) + fb.level, f32::max);
        // Stairs from each end down to its foot on the pavement.
        for i in 0..2 {
            let (top, foot) = (fb.top[i], fb.foot[i]);
            let st = &fb.stairs[i];
            let gz = ground(foot);
            match st.kind {
                // [r5-stairs] Down and back in two flights round a landing.
                StairKind::Switchback => switchback(&mut g, st, z, gz, fb.level, palette, &|q: Vec2| world.surface_height_near(q, world.ground_height(q))),
                // [r5-stairs] Round a column in a steel cage.
                StairKind::Spiral => spiral(&mut g, st, z, gz, palette),
                StairKind::Straight | StairKind::None => {
                    let rise = z - gz;
                    let run = (foot - top).length();
                    if run < 0.5 || rise < 0.5 {
                        continue;
                    }
                    let along = (foot - top) / run;
                    let yaw = along.y.atan2(along.x);
                    // [r19-photo] From the deck's edge (half its width on
                    // from the top node), not from under the deck: the first
                    // steps were inside the slab and the flight came out
                    // under it a metre below the deck's top.
                    // (`WalkGraph::level_on_leg` holds walkers at the deck's
                    // level over the same stretch.)
                    let head = nd_sim::walk::STRAIGHT_HEAD.min(run * 0.5);
                    flight(&mut g, top + along * head, z, foot, gz, w, DECK_DEPTH, palette);
                    // A column under the stair head, on the pavement.
                    let col = top + along * 0.6;
                    let cz = below(col, top);
                    g.part(Surface::Concrete).boxed(Vec3::new(col.x, (z - DECK_DEPTH + cz) * 0.5, col.y), Vec3::new(0.7, z - DECK_DEPTH - cz, 0.7), yaw, rgba(mul(concrete, 0.8)));
                }
            }
        }
    }
    // [pt-walk] Corner decks joining two footbridges' ends: a column at
    // the middle of each (the deck itself is part of its walkway, above).
    let level = nd_sim::junctions::FOOTBRIDGE_LEVEL;
    for &[p0, p1] in &world.walk.footbridge_links {
        let z = ground(p0).max(ground(p1)) + level;
        let across = (p1 - p0).normalize_or_zero();
        let mid = (p0 + p1) * 0.5;
        let cz = below(mid, p0);
        g.part(Surface::Concrete).boxed(Vec3::new(mid.x, (z - DECK_DEPTH + cz) * 0.5, mid.y), Vec3::new(0.7, z - DECK_DEPTH - cz, 0.7), across.y.atan2(across.x), rgba(mul(concrete, 0.8)));
    }
    g
}

/// One flight of stairs from `a` (the deck's edge, its top at `za`) down to
/// `b` on `zb`, `w` wide: solid concrete steps on a sloping soffit slab
/// (from `head` under the top), a steel stringer plate along each side,
/// and on each side a glass balustrade with a steel handrail, a mid rail,
/// posts standing on the stringer and a neon strip under it.
///
/// [r19-photo] Harvey: "all stairways off elevated walk platforms look
/// weird". The steps were 0.3 m risers floating up to 0.3 m over their
/// slab near the top (light under every step from the side), the rail posts
/// stood on the slab so at the top they stopped 0.45 m short of the rail,
/// and nothing closed the sides. Now: risers of about 0.17 m, each step
/// solid down to the soffit, stringers that meet the deck and the ground,
/// posts from the stringer to the rail, and the rail runs on level for a
/// stride past the foot to a newel post on the ground.
#[allow(clippy::too_many_arguments)]
fn flight(g: &mut Geometry, a: Vec2, za: f32, b: Vec2, zb: f32, w: f32, head: f32, palette: &Palette) {
    let concrete = mul(palette.concrete(0), 0.9);
    let rise = za - zb;
    let run = (b - a).length();
    if run < 0.2 || rise < 0.2 {
        return;
    }
    let along = (b - a) / run;
    let yaw = along.y.atan2(along.x);
    let side = Vec2::new(-along.y, along.x);
    let steps = (rise / STEP_RISE).round().max(1.0) as usize;
    let (r, t) = (rise / steps as f32, run / steps as f32);
    // The soffit under the flight: from under the deck's edge to the foot.
    let soffit = |s: f32| za - head - (rise - head) * (s / run);
    // The nosing line (the front edges of the treads).
    let nose = |s: f32| za - rise * (s / run);
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let inner = (w - 2.0 * STRINGER).max(0.4);
    let tread_c = rgba(mul(concrete, 1.08));
    let nosing_c = rgba(mul(palette.steel, 0.55));
    // The last tread is the ground at the foot: not drawn.
    for k in 0..steps.saturating_sub(1) {
        let (s0, s1) = (t * k as f32, t * (k + 1) as f32);
        let top = za - r * (k + 1) as f32;
        let bot = soffit(s1).min(top - 0.06) - 0.02;
        let c = a + along * ((s0 + s1) * 0.5);
        g.part(Surface::Concrete).boxed(v(c, (top + bot) * 0.5), Vec3::new(t + 0.01, top - bot, inner), yaw, tread_c);
        // A dark anti-slip strip along the front of the tread.
        let (f0, f1) = (a + along * s0, a + along * (s0 + 0.06));
        let hw = side * (inner * 0.5);
        g.part(Surface::Metal).quad_facing([v(f0 - hw, top + 0.004), v(f1 - hw, top + 0.004), v(f1 + hw, top + 0.004), v(f0 + hw, top + 0.004)], Vec3::Y, nosing_c);
    }
    // The soffit slab under the steps, meeting the deck's underside.
    g.part(Surface::Concrete).slab(v(a, za - head), v(b, zb), inner, 0.3, rgba(concrete));
    let steel = rgba(palette.steel);
    for s in [1.0f32, -1.0] {
        let o = side * s * (w * 0.5 - STRINGER * 0.5);
        let (p0, p1) = (a + o, b + o);
        // The stringer: a steel plate from over the nosings to under the
        // soffit, from the deck's edge to the ground.
        let (top0, top1) = (nose(0.0) + 0.12, nose(run) + 0.12);
        let (bot0, bot1) = (soffit(0.0) - 0.05, zb - 0.08);
        sheared_plate(g, p0, p1, (top0, bot0), (top1, bot1), side * s, STRINGER, rgba(mul(palette.steel, 0.7)));
        g.part(Surface::Glow).beam(v(p0, bot0 + 0.06) + v(side * s * (STRINGER * 0.5 + 0.02), 0.0), v(p1, bot1 + 0.14) + v(side * s * (STRINGER * 0.5 + 0.02), 0.0), 0.04, rgba(palette.footbridge_neon));
        // The balustrade: glass, a handrail, a mid rail, posts.
        let rail = |s_: f32| nose(s_.min(run)) + RAIL;
        let (r0, r1) = (v(p0, rail(0.0)), v(p1, rail(run)));
        g.part(Surface::Glass).slab(v(p0, rail(0.0) - 0.12), v(p1, rail(run) - 0.12), 0.03, RAIL - 0.3, rgba(palette.footbridge_glass));
        g.part(Surface::Metal).beam(r0, r1, 0.07, steel);
        g.part(Surface::Metal).beam(v(p0, nose(0.0) + 0.55), v(p1, nose(run) + 0.55), 0.035, steel);
        // On level a stride past the foot, down to a newel post.
        let end = p1 + along * 0.3;
        g.part(Surface::Metal).beam(r1, v(end, zb + RAIL), 0.07, steel);
        g.part(Surface::Metal).beam(v(end, zb), v(end, zb + RAIL + 0.03), 0.07, steel);
        let posts = (run / 1.2).ceil().max(1.0) as usize;
        for k in 0..posts {
            let sk = run * k as f32 / posts as f32;
            let p = p0 + along * sk;
            g.part(Surface::Metal).beam(v(p, nose(sk) + 0.1), v(p, nose(sk) + RAIL), 0.05, steel);
        }
    }
}

/// [r19-photo] A plate `thick` thick standing on the line `p0`-`p1`, its
/// top and bottom edges at `(top, bottom)` at each end (a stair stringer),
/// `out` its outward side.
fn sheared_plate(g: &mut Geometry, p0: Vec2, p1: Vec2, e0: (f32, f32), e1: (f32, f32), out: Vec2, thick: f32, c: [f32; 4]) {
    let h = out.normalize_or_zero() * (thick * 0.5);
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let (o0, o1, i0, i1) = (p0 + h, p1 + h, p0 - h, p1 - h);
    let n = Vec3::new(out.x, 0.0, out.y);
    let m = g.part(Surface::Metal);
    m.quad_facing([v(o0, e0.1), v(o1, e1.1), v(o1, e1.0), v(o0, e0.0)], n, c);
    m.quad_facing([v(i0, e0.1), v(i1, e1.1), v(i1, e1.0), v(i0, e0.0)], -n, c);
    m.quad_facing([v(o0, e0.0), v(o1, e1.0), v(i1, e1.0), v(i0, e0.0)], Vec3::Y, c);
    m.quad_facing([v(o0, e0.1), v(o1, e1.1), v(i1, e1.1), v(i0, e0.1)], -Vec3::Y, c);
    let d = (p1 - p0).normalize_or_zero();
    m.quad_facing([v(o0, e0.1), v(i0, e0.1), v(i0, e0.0), v(o0, e0.0)], Vec3::new(-d.x, 0.0, -d.y), c);
    m.quad_facing([v(o1, e1.1), v(i1, e1.1), v(i1, e1.0), v(o1, e1.0)], Vec3::new(d.x, 0.0, d.y), c);
}

/// [r19-photo] Thickness of a flight's side stringers.
const STRINGER: f32 = 0.12;

/// [r5-stairs] A switchback (`StairKind::Switchback`): the first flight
/// down the road-side half of the pavement from the deck's edge, a landing
/// on steel posts, and the second flight back down the inner half to its
/// foot beside the deck's end. `z` is the deck's height, `gz` the foot's
/// ground, `level` the bridge's height above the street.
fn switchback(g: &mut Geometry, st: &Stair, z: f32, gz: f32, level: f32, palette: &Palette, ground: &dyn Fn(Vec2) -> f32) {
    use nd_sim::walk::{SWITCHBACK_FLIGHT, SWITCHBACK_GAP, SWITCHBACK_LANDING};
    let p = &st.path;
    if p.len() < 7 {
        return;
    }
    let at = |l: f32| gz + (z - gz) * (l / level.max(0.1));
    let zm = at(p[2].1);
    let w = SWITCHBACK_FLIGHT;
    flight(g, p[1].0, z, p[2].0, zm, w, DECK_DEPTH, palette);
    flight(g, p[5].0, zm, p[6].0, gz, w, 0.35, palette);
    // The landing: one slab under both flights' ends, railed round its
    // three open sides, on two steel posts with a cross brace.
    let concrete = rgba(mul(palette.concrete(0), 0.85));
    let steel = rgba(palette.steel);
    let across = SWITCHBACK_FLIGHT * 2.0 + SWITCHBACK_GAP;
    let near = (p[2].0 + p[5].0) * 0.5;
    let mid = near + st.along * (SWITCHBACK_LANDING * 0.5);
    let yaw = st.along.y.atan2(st.along.x);
    g.part(Surface::Concrete).boxed(Vec3::new(mid.x, zm - 0.175, mid.y), Vec3::new(SWITCHBACK_LANDING, 0.35, across), yaw, concrete);
    let far = near + st.along * SWITCHBACK_LANDING;
    let half = st.out * (across * 0.5 - 0.05);
    let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
    let corners = [near - half, far - half, far + half, near + half];
    for k in 0..3 {
        let (c0, c1) = (corners[k], corners[k + 1]);
        g.part(Surface::Metal).beam(v(c0, zm + RAIL), v(c1, zm + RAIL), 0.07, steel);
        g.part(Surface::Glow).beam(v(c0, zm - 0.3), v(c1, zm - 0.3), 0.05, rgba(palette.footbridge_neon));
        let n = c0.distance(c1).ceil().max(1.0) as usize;
        for j in 0..n {
            let q = c0.lerp(c1, j as f32 / n as f32);
            g.part(Surface::Metal).beam(v(q, zm), v(q, zm + RAIL), 0.05, steel);
        }
    }
    let (b0, b1) = (far - half * 0.9 - st.along * 0.25, far + half * 0.9 - st.along * 0.25);
    // [r19-feat3] (W2) Each post down to the ground under it, on a
    // concrete footing: on a hill the ground under the landing can lie
    // metres below the stair's foot, and posts cut off at the foot's level
    // left the landing hanging over the dip.
    let foot_of = |q: Vec2| ground(q).min(zm - 0.6);
    let footing = rgba(mul(palette.concrete(0), 0.72));
    for q in [b0, b1] {
        let gq = foot_of(q);
        g.part(Surface::Metal).boxed(v(q, (gq + zm - 0.35) * 0.5), Vec3::new(0.3, zm - 0.35 - gq, 0.3), yaw, steel);
        g.part(Surface::Concrete).boxed(v(q, gq - 0.1), Vec3::new(0.6, 0.5, 0.6), yaw, footing);
    }
    g.part(Surface::Metal).beam(v(b0, foot_of(b0) + 0.4), v(b1, zm - 0.6), 0.08, steel);
    // A post under the deck's end where the first flight leaves it.
    let col = p[0].0 + st.along * 0.6;
    let gc = ground(col).min(z - DECK_DEPTH - 0.5);
    g.part(Surface::Concrete).boxed(v(col, (z - DECK_DEPTH + gc - 0.3) * 0.5), Vec3::new(0.6, z - DECK_DEPTH - gc + 0.3, 0.6), yaw, footing);
}

/// [r5-stairs] A spiral (`StairKind::Spiral`): open steel treads round a
/// concrete column, one and a half turns from the deck's end down to the
/// pavement, with a handrail and a neon strip spiralling round the outside
/// and a cage of steel posts tied by a ring at the top.
fn spiral(g: &mut Geometry, st: &Stair, z: f32, gz: f32, palette: &Palette) {
    use nd_sim::walk::{SPIRAL_INNER, SPIRAL_OUTER, SPIRAL_WALK};
    let rise = z - gz;
    if rise < 0.5 {
        return;
    }
    let steel = rgba(palette.steel);
    let tread_c = rgba(mul(palette.steel, 0.75));
    let concrete = rgba(mul(palette.concrete(0), 0.7));
    let c = st.centre;
    let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
    let height = |f: f32| z - rise * f;
    // The column, through the stair to above the top rail, on a plinth.
    g.part(Surface::Concrete).cylinder(c, SPIRAL_INNER, SPIRAL_INNER, gz, z + RAIL + 0.4, 8, concrete);
    g.part(Surface::Concrete).cylinder(c, SPIRAL_OUTER + 0.2, SPIRAL_OUTER + 0.15, gz - 0.2, gz + 0.12, 10, concrete);
    // The treads: thin steel wedges, open between (no risers).
    let steps = (rise / SPIRAL_STEP_RISE).ceil().max(2.0) as usize;
    for k in 0..steps - 1 {
        let (f0, f1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
        let h = height(f1);
        let (i0, o0, i1, o1) = (st.spiral_point(f0, SPIRAL_INNER), st.spiral_point(f0, SPIRAL_OUTER), st.spiral_point(f1, SPIRAL_INNER), st.spiral_point(f1, SPIRAL_OUTER));
        let t = 0.08;
        let m = g.part(Surface::Metal);
        m.quad_facing([v(i0, h), v(o0, h), v(o1, h), v(i1, h)], Vec3::Y, tread_c);
        m.quad_facing([v(i0, h - t), v(i1, h - t), v(o1, h - t), v(o0, h - t)], -Vec3::Y, tread_c);
        let mo = (o0 + o1) * 0.5 - c;
        m.quad_facing([v(o0, h - t), v(o1, h - t), v(o1, h), v(o0, h)], Vec3::new(mo.x, 0.0, mo.y), tread_c);
        // The leading edge faces back up the stair.
        let back = st.spiral_point(f0 - 0.02, SPIRAL_WALK) - st.spiral_point(f0, SPIRAL_WALK);
        m.quad_facing([v(i0, h - t), v(o0, h - t), v(o0, h), v(i0, h)], Vec3::new(back.x, 0.0, back.y), tread_c);
    }
    // The handrail, neon strip and balusters round the outside.
    let pieces = 18;
    let ro = SPIRAL_OUTER - 0.06;
    for k in 0..pieces {
        let (f0, f1) = (k as f32 / pieces as f32, (k + 1) as f32 / pieces as f32);
        let (p0, p1) = (st.spiral_point(f0, ro), st.spiral_point(f1, ro));
        let (h0, h1) = (height(f0), height(f1));
        g.part(Surface::Metal).beam(v(p0, h0 + RAIL), v(p1, h1 + RAIL), 0.07, steel);
        g.part(Surface::Glow).beam(v(p0, h0 - 0.12), v(p1, h1 - 0.12), 0.05, rgba(palette.footbridge_neon));
        g.part(Surface::Metal).beam(v(p0, h0 - 0.05), v(p0, h0 + RAIL), 0.04, steel);
    }
    // The cage: posts round the tower from the plinth to a ring over the
    // deck's rail, left open on the deck's side and over the foot.
    let cage = SPIRAL_OUTER + 0.1;
    let ring: Vec<Vec2> = (0..8).map(|k| c + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 8.0) * cage).collect();
    let top_ring = z + RAIL + 0.3;
    let to_foot = (st.foot().unwrap_or(c) - c).normalize_or_zero();
    for (k, &q) in ring.iter().enumerate() {
        let dir = (q - c).normalize_or_zero();
        let r = ring[(k + 1) % ring.len()];
        let open = dir.dot(-st.along) > 0.8 || dir.dot(to_foot) > 0.8;
        if !open {
            g.part(Surface::Metal).beam(v(q, gz + 0.1), v(q, top_ring), 0.09, steel);
            // A diagonal tie to the next post.
            g.part(Surface::Metal).beam(v(q, gz + 2.2), v(r, gz + 4.4), 0.04, steel);
        }
        g.part(Surface::Metal).beam(v(q, top_ring), v(r, top_ring), 0.08, steel);
    }
}

/// [r5-stairs] Rise of a spiral's treads.
const SPIRAL_STEP_RISE: f32 = 0.2;

/// [walk-crossings] The footbridges' decks joined end to end into runs:
/// each a line of points (the tops of the bridges, in order) and whether
/// it closes on itself (a ring round a junction).
pub fn deck_runs(world: &World) -> Vec<(Vec<Vec2>, bool)> {
    let key = |p: Vec2| (p.x.to_bits(), p.y.to_bits());
    let mut pieces: Vec<[Vec2; 2]> = world.walk.footbridges.iter().map(|f| f.top).collect();
    pieces.extend(world.walk.footbridge_links.iter().copied());
    pieces.retain(|p| p[0].distance(p[1]) > 1e-3);
    let mut by_point: std::collections::HashMap<(u32, u32), Vec<usize>> = std::collections::HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for q in p {
            by_point.entry(key(*q)).or_default().push(i);
        }
    }
    let mut used = vec![false; pieces.len()];
    let mut runs = Vec::new();
    // Walk on from `at` along unused pieces until the run ends or closes.
    let extend = |start: usize, from: Vec2, used: &mut Vec<bool>| -> (Vec<Vec2>, bool) {
        let mut pts = vec![from];
        let mut i = start;
        let mut at = from;
        loop {
            used[i] = true;
            let p = pieces[i];
            let next = if key(p[0]) == key(at) { p[1] } else { p[0] };
            pts.push(next);
            at = next;
            if key(at) == key(from) {
                pts.pop();
                return (pts, true);
            }
            let Some(&j) = by_point.get(&key(at)).and_then(|v| v.iter().find(|&&j| !used[j])) else { return (pts, false) };
            i = j;
        }
    };
    // Open runs first, from their free ends (points with one piece).
    for (i, p) in pieces.iter().enumerate() {
        for q in p {
            if !used[i] && by_point.get(&key(*q)).is_some_and(|v| v.len() == 1) {
                let (pts, closed) = extend(i, *q, &mut used);
                runs.push((pts, closed));
            }
        }
    }
    for i in 0..pieces.len() {
        if !used[i] {
            let (pts, closed) = extend(i, pieces[i][0], &mut used);
            runs.push((pts, closed));
        }
    }
    runs
}

/// [r19-photo] Where a flight leaves a deck: the bridge end's top node,
/// the way the stairs go (`along`), the bridge's way out at that end, and
/// the stretch of the deck's side (offsets from the top along the bridge's
/// way out) that is open for the flight.
#[derive(Clone, Copy, Debug)]
struct StairHead {
    top: Vec2,
    along: Vec2,
    out: Vec2,
    open: (f32, f32),
}

/// [r19-photo] Every stair head of every footbridge. The flights leave the
/// deck through its side (they run along the pavement, the deck across the
/// road), where the glass balustrade ran on unbroken: people walked
/// through the glass, and the deck's end had no rail at all.
fn stair_heads(world: &World) -> Vec<StairHead> {
    let half = nd_sim::junctions::FOOTBRIDGE_WIDTH * 0.5;
    let mut v = Vec::new();
    for fb in &world.walk.footbridges {
        for i in 0..2 {
            let (top, other) = (fb.top[i], fb.top[1 - i]);
            let out = (top - other).normalize_or_zero();
            let st = &fb.stairs[i];
            let (along, open) = match st.kind {
                StairKind::Switchback => {
                    let o = (nd_sim::walk::SWITCHBACK_FLIGHT + nd_sim::walk::SWITCHBACK_GAP) * 0.5;
                    (st.along, (-o - nd_sim::walk::SWITCHBACK_FLIGHT * 0.5 - 0.05, -o + nd_sim::walk::SWITCHBACK_FLIGHT * 0.5 + 0.05))
                }
                StairKind::Spiral => (st.along, (-0.9, half)),
                StairKind::Straight | StairKind::None => {
                    let d = fb.foot[i] - top;
                    if d.length() < 0.5 || fb.joined[i] || fb.path_join.is_some_and(|pj| pj.0 == i) {
                        continue;
                    }
                    (d.normalize(), (-fb.width * 0.5, half + 0.1))
                }
            };
            v.push(StairHead { top, along, out, open });
        }
    }
    v
}

/// [walk-crossings] One walkway along `pts` at height `z`: the deck, its
/// paving, glass balustrades with a steel top rail and posts, and a neon
/// strip under each edge, all following the line round its corners.
/// [r19-photo] The balustrade opens where a flight leaves (`heads`), and a
/// free end at a stair head is railed across.
fn walkway(g: &mut Geometry, pts: &[Vec2], closed: bool, z: f32, w: f32, palette: &Palette, heads: &[StairHead]) {
    if pts.len() < 2 {
        return;
    }
    let concrete = mul(palette.concrete(0), 0.9);
    // A closed ring is drawn once round and back to its start, with the
    // first corner repeated so the seam is mitred like the rest.
    // A free end (a stair head) runs on half the deck's width, so the
    // deck covers the head of the stairs.
    let line: Vec<Vec2> = if closed {
        let mut v = pts.to_vec();
        v.push(pts[0]);
        v.push(pts[1]);
        v
    } else {
        let mut v = pts.to_vec();
        let n = v.len();
        let (d0, d1) = ((v[0] - v[1]).normalize_or_zero(), (v[n - 1] - v[n - 2]).normalize_or_zero());
        v[0] += d0 * w * 0.5;
        v[n - 1] += d1 * w * 0.5;
        v
    };
    let pts = &line[..if closed { pts.len() } else { line.len() }];
    let span = |v: &[Vec2]| if closed { v[1..].to_vec() } else { v.to_vec() };
    let off_line = |o: f32| span(&crate::mesh::offset_path(&line, o));
    let deck_l = off_line(-w * 0.5);
    let deck_r = off_line(w * 0.5);
    // The deck: its top, sides and underside between the two edges.
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    for i in 0..deck_l.len().saturating_sub(1) {
        let (l0, l1, r0, r1) = (deck_l[i], deck_l[i + 1], deck_r[i], deck_r[i + 1]);
        let c = rgba(concrete);
        g.part(Surface::Concrete).quad_facing([up(l0, z), up(l1, z), up(r1, z), up(r0, z)], Vec3::Y, c);
        g.part(Surface::Concrete).quad_facing([up(l0, z - DECK_DEPTH), up(r0, z - DECK_DEPTH), up(r1, z - DECK_DEPTH), up(l1, z - DECK_DEPTH)], -Vec3::Y, c);
        let d = (l1 - l0).normalize_or_zero();
        let out_l = Vec3::new(d.y, 0.0, -d.x);
        g.part(Surface::Concrete).quad_facing([up(l0, z - DECK_DEPTH), up(l1, z - DECK_DEPTH), up(l1, z), up(l0, z)], out_l, c);
        g.part(Surface::Concrete).quad_facing([up(r0, z - DECK_DEPTH), up(r1, z - DECK_DEPTH), up(r1, z), up(r0, z)], -out_l, c);
    }
    if !closed {
        let n = deck_l.len();
        let d0 = (pts[1] - pts[0]).normalize_or_zero();
        let d1 = (pts[n - 1] - pts[n - 2]).normalize_or_zero();
        let c = rgba(concrete);
        g.part(Surface::Concrete).quad_facing([up(deck_l[0], z - DECK_DEPTH), up(deck_r[0], z - DECK_DEPTH), up(deck_r[0], z), up(deck_l[0], z)], Vec3::new(-d0.x, 0.0, -d0.y), c);
        g.part(Surface::Concrete).quad_facing([up(deck_l[n - 1], z - DECK_DEPTH), up(deck_r[n - 1], z - DECK_DEPTH), up(deck_r[n - 1], z), up(deck_l[n - 1], z)], Vec3::new(d1.x, 0.0, d1.y), c);
    }
    // The paving on top.
    let pave_l = off_line(-(w - 0.3) * 0.5);
    let pave_r = off_line((w - 0.3) * 0.5);
    for i in 0..pave_l.len().saturating_sub(1) {
        g.part(Surface::Paving).quad_facing([up(pave_l[i], z + 0.02), up(pave_l[i + 1], z + 0.02), up(pave_r[i + 1], z + 0.02), up(pave_r[i], z + 0.02)], Vec3::Y, rgba(mul(concrete, 1.15)));
    }
    // Each edge: glass, the top rail, posts, the neon strip below.
    let balustrade = |g: &mut Geometry, a: Vec2, b: Vec2, end_post: bool| {
        let mid_y = z + RAIL * 0.5 + 0.05;
        g.part(Surface::Glass).slab(up(a, mid_y), up(b, mid_y), 0.04, RAIL * 0.5, rgba(palette.footbridge_glass));
        g.part(Surface::Metal).beam(up(a, z + RAIL), up(b, z + RAIL), 0.08, rgba(palette.steel));
        let len = a.distance(b);
        let posts = (len / 2.5).ceil().max(1.0) as usize;
        for k in 0..posts + usize::from(end_post) {
            let p = a.lerp(b, k as f32 / posts as f32);
            g.part(Surface::Metal).beam(up(p, z), up(p, z + RAIL), 0.06, rgba(palette.steel));
        }
    };
    for s in [-1.0f32, 1.0] {
        let edge = off_line(s * (w * 0.5 - 0.06));
        for i in 0..edge.len().saturating_sub(1) {
            let (a, b) = (edge[i], edge[i + 1]);
            g.part(Surface::Glow).beam(up(a, z - DECK_DEPTH + 0.05), up(b, z - DECK_DEPTH + 0.05), 0.07, rgba(palette.footbridge_neon));
            // [r19-photo] The stretch a flight leaves through stays open.
            let len = a.distance(b);
            let dir = if len > 1e-3 { (b - a) / len } else { Vec2::X };
            let mut cut: Option<(f32, f32)> = None;
            for h in heads {
                let m = (a + b) * 0.5 - h.top;
                let side = m.dot(h.along);
                if dir.dot(h.out).abs() < 0.9 || side <= 0.0 || side > w {
                    continue;
                }
                let u = |o: f32| (h.top + h.out * o - a).dot(dir);
                let (u0, u1) = (u(h.open.0), u(h.open.1));
                cut = Some((u0.min(u1), u0.max(u1)));
            }
            match cut {
                Some((u0, u1)) if u1 > 0.0 && u0 < len => {
                    if u0 > 0.3 {
                        balustrade(g, a, a + dir * u0, true);
                    }
                    if u1 < len - 0.3 {
                        balustrade(g, a + dir * u1, b, false);
                    }
                }
                _ => balustrade(g, a, b, false),
            }
        }
    }
    // [r19-photo] A free end at a stair head is railed across (people
    // stood at the open end of a deck six metres up).
    if !closed {
        let (el, er) = (off_line(-(w * 0.5 - 0.06)), off_line(w * 0.5 - 0.06));
        let n = el.len();
        for (end, top, inward) in [(0usize, pts[0], (pts[1] - pts[0]).normalize_or_zero()), (n - 1, pts[pts.len() - 1], (pts[pts.len() - 2] - pts[pts.len() - 1]).normalize_or_zero())] {
            let half = w * 0.5;
            if heads.iter().any(|h| h.top.distance(top + inward * half) < 0.05) {
                let (l, r) = (el[end] + inward * 0.06, er[end] + inward * 0.06);
                balustrade(g, l, r, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::junctions::CrossingUpgrade;
    use nd_sim::{LandUse, WorldConfig};

    #[test]
    fn a_footbridge_is_drawn_up_at_its_walkway() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
        w.add_zone(vec![Vec2::new(-200.0, 8.0), Vec2::new(200.0, 8.0), Vec2::new(200.0, 60.0), Vec2::new(-200.0, 60.0)], LandUse::Residential);
        // [r27-crossings] No automatic mid-block zebras: paint one.
        w.economy.treasury = 1.0e6;
        w.place_crosswalk(Vec2::new(100.0, 0.0), CrossingUpgrade::None).expect("a zebra placed");
        let cr = w.walk.crossings.iter().position(|c| c.kind == nd_sim::walk::CrossingKind::Zebra).expect("a zebra") as u32;
        w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
        let g = footbridges(&w, &Palette::default());
        let top = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MIN, f32::max);
        assert!(top > nd_sim::junctions::FOOTBRIDGE_LEVEL, "the balustrade stands over the walkway: {top}");
        assert!(g.iter().any(|(s, m)| s == Surface::Glow && !m.positions.is_empty()), "neon strips");
    }

    /// [footbridge] The zebra (and its beacons) under a footbridge is not
    /// painted: the bridge replaced it.
    #[test]
    fn the_zebra_under_a_footbridge_is_not_painted() {
        use crate::street::{generate_street, StreetInput, StreetLayer};
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 2, 2);
        w.add_zone(vec![Vec2::new(-200.0, 8.0), Vec2::new(200.0, 8.0), Vec2::new(200.0, 60.0), Vec2::new(-200.0, 60.0)], LandUse::Residential);
        w.economy.treasury = 1.0e6;
        w.place_crosswalk(Vec2::new(100.0, 0.0), CrossingUpgrade::None).expect("a zebra placed");
        let cr = w.walk.crossings.iter().position(|c| c.kind == nd_sim::walk::CrossingKind::Zebra).expect("a zebra") as u32;
        let mid = w.walk.crossings[cr as usize].mid;
        w.set_crossing_upgrade(cr, CrossingUpgrade::Footbridge).unwrap();
        let closed = w.closed_crosswalks();
        assert_eq!(closed, vec![mid]);
        let pal = Palette::default();
        let paint_near = |closed: &[Vec2]| {
            let g = generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: 1, heights: &[], inner: &[], layer: StreetLayer::Surface, closed, joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras() });
            // The street runs along x: the zebra's stripes lie across it.
            let paint = g.get(Surface::Paint).positions.iter().filter(|p| (p[0] - mid.x).abs() < 1.4 && (p[2] - mid.y).abs() < 9.0).count();
            // The beacons' lamps (2.6-2.9 m up), not a street lamp's glow nearby.
            let beacons = g.get(Surface::Glow).positions.iter().filter(|p| Vec2::new(p[0], p[2]).distance(mid) < 12.0 && (2.5..3.0).contains(&p[1])).count();
            (paint, beacons)
        };
        let (paint, beacons) = paint_near(&[]);
        let (left, beacons_left) = paint_near(&closed);
        assert!(beacons > 0 && beacons_left == 0, "the beacons go: {beacons} -> {beacons_left}");
        assert!(paint >= left + 40, "the stripes go: {paint} -> {left}");
    }

    /// Review #4: on a footbridge across a way at 45 degrees the steps run
    /// across the stair and the stair-head columns stand square to it (they
    /// were turned by twice the angle).
    #[test]
    fn steps_lie_across_their_stair_at_any_angle() {
        for deg in [45.0f32, 30.0, 0.0] {
            let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
            let across = Vec2::new(deg.to_radians().cos(), deg.to_radians().sin());
            let along = Vec2::new(-across.y, across.x);
            let (t0, t1) = (Vec2::new(10.0, 10.0), Vec2::new(10.0, 10.0) + across * 16.0);
            let width = 3.0;
            w.walk.footbridges.push(nd_sim::walk::Footbridge { crossing: 0, top: [t0, t1], foot: [t0 + along * 9.0, t1 + along * 9.0], level: 5.4, width, nodes: [0; 4], joined: [false; 2], path_join: None, stairs: Default::default() });
            let g = footbridges(&w, &Palette::default());
            // [r19-photo] The steps' risers (solid steps, each its own
            // height down to the soffit): every upright concrete face
            // square to the stair is the width between the stringers.
            let m = g.get(Surface::Concrete);
            let mut faces = Vec::new();
            for t in m.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
                if n.y.abs() > 0.05 || n == Vec3::ZERO || Vec2::new(n.x, n.z).dot(along).abs() < 0.95 {
                    continue;
                }
                let across = Vec2::new(-n.z, n.x);
                let (a, b) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
                    let s = Vec2::new(p.x, p.z).dot(across);
                    (a.min(s), b.max(s))
                });
                faces.push(b - a);
            }
            let want = width - 2.0 * STRINGER;
            assert!(faces.iter().filter(|f| (**f - want).abs() < 0.05).count() >= 20, "steps at {deg}: {faces:?}");
            // The stair-head column (0.7 m) and the deck's long sides are
            // the only other faces: nothing turned askew.
            assert!(faces.iter().all(|f| (*f - want).abs() < 0.05 || (*f - 0.7).abs() < 0.05 || *f > 3.0), "steps at {deg}: {faces:?}");
        }
    }
}
