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
use nd_sim::walk::{DeckPlan, Flight, SpiralFlight, Stair, StairKind, STRINGER};
use nd_sim::World;

/// Depth of the walkway deck.
const DECK_DEPTH: f32 = 0.45;
/// The grit of an anti-slip strip.
const STRIP: [f32; 4] = [0.050, 0.050, 0.053, 1.0];
/// Balustrade height.
const RAIL: f32 = 1.1;

/// Every footbridge of the walk graph.
pub fn footbridges(world: &World, palette: &Palette) -> Geometry {
    let mut g = Geometry::default();
    let concrete = mul(palette.concrete(0), 0.9);
    // [r45-crowd] How high the decks and the steps are is worked out in the
    // sim (`walk::BridgeFloors`), for those who walk on them too.
    let floors = &world.walk.floors;
    let below = |q: Vec2, node: Vec2| world.surface_height_near(q, world.node_base(node));
    // [walk-crossings] The walkways: each run of decks joined end to end
    // (footbridges round a junction and the corner decks between them) is
    // one walkway, drawn along its line with mitred corners, so the ring
    // reads as one continuous deck with unbroken rails (G14) rather than
    // slabs crossing at every corner.
    let (heads, decks) = (stair_heads(world), decks(world));
    for deck in &decks {
        walkway(&mut g, deck, &decks, palette, &heads);
    }
    for h in &heads {
        landing(&mut g, h, &decks, &heads, palette);
    }
    for (k, fb) in world.walk.footbridges.iter().enumerate() {
        // Stairs from each end down to its foot on the pavement.
        for i in 0..2 {
            let st = &fb.stairs[i];
            let (top, foot) = (fb.top[i], fb.foot[i]);
            let (z, gz) = (floors.deck(top), floors.foot(k, i));
            let flights = if fb.joined[i] { Vec::new() } else { st.flights(top, foot, z, gz) };
            match st.kind {
                // [r5-stairs] Down and back in two flights round a landing.
                StairKind::Switchback => switchback(&mut g, st, &flights, z, palette, &|q: Vec2| world.surface_height_near(q, world.ground_height(q))),
                // [r5-stairs] Round a column in a steel cage.
                StairKind::Spiral => spiral(&mut g, &st.spiral(z, gz), st, palette),
                StairKind::Straight | StairKind::None => {
                    let Some(fl) = flights.first() else { continue };
                    // (Up from the deck to a sidewalk that lies higher, its
                    // last step is the deck's.)
                    flight(&mut g, fl, fb.width, DECK_DEPTH, fl.a == foot, palette);
                    // A column under the stair head, on the pavement.
                    let along = (foot - top).normalize_or_zero();
                    let col = top + along * 0.6;
                    let cz = below(col, top);
                    g.part(Surface::Concrete).boxed(Vec3::new(col.x, (z - DECK_DEPTH + cz) * 0.5, col.y), Vec3::new(0.7, z - DECK_DEPTH - cz, 0.7), along.y.atan2(along.x), rgba(mul(concrete, 0.8)));
                }
            }
        }
    }
    // [pt-walk] Corner decks joining two footbridges' ends: a column at
    // the middle of each (the deck itself is part of its walkway, above).
    for &[p0, p1] in &world.walk.footbridge_links {
        let z = floors.deck(p0);
        let across = (p1 - p0).normalize_or_zero();
        let mid = (p0 + p1) * 0.5;
        let cz = below(mid, p0);
        g.part(Surface::Concrete).boxed(Vec3::new(mid.x, (z - DECK_DEPTH + cz) * 0.5, mid.y), Vec3::new(0.7, z - DECK_DEPTH - cz, 0.7), across.y.atan2(across.x), rgba(mul(concrete, 0.8)));
    }
    g
}

/// One flight of stairs, `w` wide, as `fl` has its steps: solid concrete
/// steps on a sloping soffit slab (from `head` under the top), a steel
/// stringer plate along each side, and on each side a glass balustrade with a
/// steel handrail, a mid rail, posts standing on the stringer and a neon strip
/// under it.
///
/// [r19-photo] Harvey: "all stairways off elevated walk platforms look
/// weird". The steps were 0.3 m risers floating up to 0.3 m over their
/// slab near the top (light under every step from the side), the rail posts
/// stood on the slab so at the top they stopped 0.45 m short of the rail,
/// and nothing closed the sides. Now: risers of about 0.17 m, each step
/// solid down to the soffit, stringers that meet the deck and the ground,
/// posts from the stringer to the rail, and the rail runs on level for a
/// stride past the foot to a newel post on the ground.
///
/// [r45-crowd] `landing`: at its foot is a landing or a deck, which starts
/// past the last step (on the ground the paving is the last step).
fn flight(g: &mut Geometry, fl: &Flight, w: f32, head: f32, landing: bool, palette: &Palette) {
    let Flight { a, za, b, zb } = *fl;
    let concrete = mul(palette.concrete(0), 0.9);
    let rise = za - zb;
    let run = (b - a).length();
    if run < 0.2 {
        return;
    }
    let along = (b - a) / run;
    let yaw = along.y.atan2(along.x);
    let side = Vec2::new(-along.y, along.x);
    let (steps, r, t) = fl.steps();
    let landing = landing || steps == 1;
    // The soffit under the flight: from under the deck's edge to the foot,
    // all the way under the steps. ([r45-crowd] It met the ground at the
    // nosings' line: over the lowest third of the steps, which lay in it.)
    let low = zb - r - 0.02;
    let soffit = |s: f32| za - head - (za - head - low) * (s / run);
    // The nosing line (the front edges of the treads).
    let nose = |s: f32| za - rise * (s / run);
    let v = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let inner = (w - 2.0 * STRINGER).max(0.4);
    let tread_c = rgba(mul(concrete, 1.08));
    for k in 0..if landing { steps } else { steps - 1 } {
        let (s0, s1) = (t * k as f32, t * (k + 1) as f32);
        let top = za - r * (k + 1) as f32;
        let bot = soffit(s1).min(top - 0.06) - 0.02;
        let c = a + along * ((s0 + s1) * 0.5);
        g.part(Surface::Concrete).boxed(v(c, (top + bot) * 0.5), Vec3::new(t + 0.01, top - bot, inner), yaw, tread_c);
        // A dark, dull anti-slip strip along the front of the tread, where the
        // foot leaves it on the way down.
        let (f0, f1) = (a + along * (s1 - 0.06), a + along * (s1 - 0.01));
        let hw = side * (inner * 0.5);
        g.part(Surface::Concrete).quad_facing([v(f0 - hw, top + 0.004), v(f1 - hw, top + 0.004), v(f1 + hw, top + 0.004), v(f0 + hw, top + 0.004)], Vec3::Y, STRIP);
    }
    // The soffit slab under the steps, meeting the deck's underside.
    g.part(Surface::Concrete).slab(v(a, za - head), v(b, low), inner, 0.3, rgba(concrete));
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

/// [r5-stairs] A switchback (`StairKind::Switchback`): the first flight
/// down the road-side half of the pavement from the deck's edge, a landing
/// on steel posts, and the second flight back down the inner half to its
/// foot beside the deck's end. `z` is the deck's height.
fn switchback(g: &mut Geometry, st: &Stair, flights: &[Flight], z: f32, palette: &Palette, ground: &dyn Fn(Vec2) -> f32) {
    use nd_sim::walk::{SWITCHBACK_FLIGHT, SWITCHBACK_GAP, SWITCHBACK_LANDING};
    let p = &st.path;
    let [down, back] = flights else { return };
    let zm = down.zb;
    let w = SWITCHBACK_FLIGHT;
    flight(g, down, w, DECK_DEPTH, true, palette);
    flight(g, back, w, 0.35, false, palette);
    // The landing: one slab under both flights' ends, railed round its
    // three open sides, on two steel posts with a cross brace.
    let concrete = rgba(mul(palette.concrete(0), 0.85));
    let steel = rgba(palette.steel);
    let across = SWITCHBACK_FLIGHT * 2.0 + SWITCHBACK_GAP;
    let near = (p[3].0 + p[6].0) * 0.5;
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
/// concrete column, one and a quarter turns from the deck's side down to the
/// pavement, with a handrail and a neon strip spiralling round the outside
/// and a cage of steel posts tied by a ring at the top.
fn spiral(g: &mut Geometry, down: &SpiralFlight, st: &Stair, palette: &Palette) {
    use nd_sim::walk::{SPIRAL_INNER, SPIRAL_OUTER, SPIRAL_WALK};
    let SpiralFlight { z, gz, .. } = *down;
    let rise = z - gz;
    if rise < 0.5 {
        return;
    }
    let steel = rgba(palette.steel);
    let tread_c = rgba(mul(palette.steel, 0.75));
    let concrete = rgba(mul(palette.concrete(0), 0.7));
    let c = st.center;
    let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
    let height = |f: f32| z - rise * f;
    // The column, through the stair to above the top rail, on a plinth.
    g.part(Surface::Concrete).cylinder(c, SPIRAL_INNER, SPIRAL_INNER, gz, z + RAIL + 0.4, 8, concrete);
    g.part(Surface::Concrete).cylinder(c, SPIRAL_OUTER + 0.2, SPIRAL_OUTER + 0.2, gz - 0.35, gz + 0.02, 10, concrete);
    // The treads: thin steel wedges, open between (no risers).
    let (steps, _) = down.steps();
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
    // deck's rail, left open over the foot. [r45-crowd] On the deck's side they
    // carry the deck, which lies over that half of the tower.
    let cage = SPIRAL_OUTER + 0.1;
    let ring: Vec<Vec2> = (0..8).map(|k| c + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 8.0) * cage).collect();
    let top_ring = z + RAIL + 0.3;
    let to_foot = (st.foot().unwrap_or(c) - c).normalize_or_zero();
    let under = |q: Vec2| (q - c).dot(st.along) < 0.15;
    for (k, &q) in ring.iter().enumerate() {
        let dir = (q - c).normalize_or_zero();
        let r = ring[(k + 1) % ring.len()];
        if dir.dot(to_foot) <= 0.8 {
            g.part(Surface::Metal).beam(v(q, gz + 0.1), v(q, if under(q) { z - DECK_DEPTH } else { top_ring }), 0.09, steel);
            // A diagonal tie to the next post.
            g.part(Surface::Metal).beam(v(q, gz + 2.2), v(r, gz + 4.4), 0.04, steel);
        }
        if !under(q) && !under(r) {
            g.part(Surface::Metal).beam(v(q, top_ring), v(r, top_ring), 0.08, steel);
        }
    }
}

/// [r19-photo] Where a stair leaves a deck: the ground plan of the way out to
/// it, from the middle of the deck over its side to the first step, and the
/// deck's height.
///
/// The flights leave the deck through its side (they run along the sidewalk,
/// the deck across the road), where the glass balustrade ran on unbroken:
/// people walked through the glass, and the deck's end had no rail at all.
#[derive(Clone, Copy, Debug)]
struct StairHead {
    out: [Vec2; 4],
    /// How far past the deck's own edge the first step is (a straight flight
    /// that leaves a deck at an angle, or beside a corner deck).
    past: f32,
    z: f32,
}

/// [r19-photo] Every stair head of every footbridge.
fn stair_heads(world: &World) -> Vec<StairHead> {
    use nd_sim::walk::{SPIRAL_INNER, SPIRAL_OUTER, SPIRAL_SHIFT, SWITCHBACK_FLIGHT, SWITCHBACK_GAP};
    let half = nd_sim::junctions::FOOTBRIDGE_WIDTH * 0.5;
    let mut v = Vec::new();
    for fb in &world.walk.footbridges {
        for (st, top) in fb.stairs.iter().zip(fb.top) {
            // (Its near and far side, across from the deck's end; its first step.)
            let (lo, hi, to) = match st.kind {
                StairKind::None => continue,
                StairKind::Straight => (-half, half, st.head),
                StairKind::Switchback => {
                    let o = (SWITCHBACK_FLIGHT + SWITCHBACK_GAP) * 0.5;
                    (-o - SWITCHBACK_FLIGHT * 0.5, -o + SWITCHBACK_FLIGHT * 0.5, half)
                }
                StairKind::Spiral => (SPIRAL_SHIFT + SPIRAL_INNER, SPIRAL_SHIFT + SPIRAL_OUTER, half),
            };
            let at = |o: f32, s: f32| top + st.out * o + st.along * s;
            v.push(StairHead { out: [at(lo, 0.0), at(hi, 0.0), at(hi, to), at(lo, to)], past: to - half, z: world.walk.floors.deck(top) });
        }
    }
    v
}

/// [r45-crowd] The deck between a walkway's edge and a straight flight that
/// starts past it, railed along its sides.
fn landing(g: &mut Geometry, h: &StairHead, decks: &[Deck], heads: &[StairHead], palette: &Palette) {
    if h.past < 0.02 {
        return;
    }
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let [a, b, c, d] = h.out;
    let concrete = mul(palette.concrete(0), 0.9);
    let color = rgba(concrete);
    let (top, bottom) = (h.z, h.z - DECK_DEPTH);
    let m = g.part(Surface::Concrete);
    m.quad_facing([up(a, top), up(b, top), up(c, top), up(d, top)], Vec3::Y, color);
    m.quad_facing([up(a, bottom), up(d, bottom), up(c, bottom), up(b, bottom)], -Vec3::Y, color);
    for (p, q) in [(b, c), (d, a)] {
        let side = (q - p).normalize_or_zero().perp();
        let out = if side.dot((a + c) * 0.5 - p) > 0.0 { -side } else { side };
        m.quad_facing([up(p, bottom), up(q, bottom), up(q, top), up(p, top)], Vec3::new(out.x, 0.0, out.y), color);
    }
    let y = h.z + nd_sim::walk::DECK_PAVING;
    g.part(Surface::Paving).quad_facing([up(a, y), up(b, y), up(c, y), up(d, y)], Vec3::Y, rgba(mul(concrete, 1.15)));
    let aside = (b - a).normalize_or_zero() * 0.06;
    for (p, q) in [(a + aside, d + aside), (b - aside, c - aside)] {
        balustrade(g, p, q, h.z, taken(p, q, h.z, decks.iter(), heads), false, palette);
    }
}

/// [r45-crowd] A walkway (`nd_sim::walk::DeckPlan`) and how high it lies.
struct Deck {
    plan: DeckPlan,
    z: f32,
}

fn decks(world: &World) -> Vec<Deck> {
    world.walk.deck_plans().into_iter().map(|plan| Deck { z: world.walk.floors.deck(plan.at), plan }).collect()
}

/// [r45-crowd] The stretch of the line from `a` to `b` over the four-cornered
/// deck `q`, a hand's width in from its edge, in meters from `a`.
fn stretch_over(a: Vec2, b: Vec2, q: &[Vec2; 4]) -> Option<(f32, f32)> {
    const IN: f32 = 0.12;
    let (len, dir) = (a.distance(b), (b - a).normalize_or_zero());
    let around = (q[2] - q[0]).perp_dot(q[3] - q[1]).signum();
    let (mut lo, mut hi) = (0.0f32, len);
    for i in 0..4 {
        let inward = (q[(i + 1) % 4] - q[i]).normalize_or_zero().perp() * around;
        let (off, going) = ((a - q[i]).dot(inward) - IN, dir.dot(inward));
        if going.abs() < 1e-4 {
            if off < 0.0 {
                return None;
            }
        } else if going > 0.0 {
            lo = lo.max(-off / going);
        } else {
            hi = hi.min(-off / going);
        }
    }
    (hi > lo).then_some((lo, hi))
}

/// [r45-crowd] The stretches of the line from `a` to `b` at the height `z` that
/// lie on one of these `decks` or in the way out to a flight, where no rail
/// may stand.
fn taken<'a>(a: Vec2, b: Vec2, z: f32, decks: impl Iterator<Item = &'a Deck>, heads: &[StairHead]) -> Vec<(f32, f32)> {
    let level = |h: f32| (h - z).abs() < 1.5;
    let mut v: Vec<(f32, f32)> = decks.filter(|o| level(o.z)).flat_map(|o| o.plan.legs()).filter_map(|q| stretch_over(a, b, &q)).collect();
    v.extend(heads.iter().filter(|h| level(h.z)).filter_map(|h| stretch_over(a, b, &h.out)));
    v
}

/// A balustrade from `a` to `b` on a deck at `z`, but for the stretches `open`:
/// glass, the top rail, posts (one at `b` where it `stops` there).
fn balustrade(g: &mut Geometry, a: Vec2, b: Vec2, z: f32, mut open: Vec<(f32, f32)>, stops: bool, palette: &Palette) {
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let (len, dir) = (a.distance(b), (b - a).normalize_or_zero());
    open.push((len, len));
    open.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut from = 0.0f32;
    for (lo, hi) in open {
        let lo = lo.min(len);
        // (A stub at an opening is left out.)
        if lo - from > 0.3 || (from == 0.0 && lo == len) {
            let (p, q, mid_y) = (a + dir * from, a + dir * lo, z + RAIL * 0.5 + 0.05);
            g.part(Surface::Glass).slab(up(p, mid_y), up(q, mid_y), 0.04, RAIL * 0.5, rgba(palette.footbridge_glass));
            g.part(Surface::Metal).beam(up(p, z + RAIL), up(q, z + RAIL), 0.08, rgba(palette.steel));
            let posts = ((lo - from) / 2.5).ceil().max(1.0) as usize;
            for k in 0..posts + usize::from(stops || lo < len) {
                let at = p.lerp(q, k as f32 / posts as f32);
                g.part(Surface::Metal).beam(up(at, z), up(at, z + RAIL), 0.06, rgba(palette.steel));
            }
        }
        from = from.max(hi);
    }
}

/// [walk-crossings] One walkway: the deck, its paving, glass balustrades with
/// a steel top rail and posts, and a neon strip under each edge, all following
/// the line around its corners. [r19-photo] The balustrade opens where a
/// flight leaves (`heads`), and a free end is railed across. [r45-crowd] No
/// rail stands on another walkway's deck (`all` of them).
fn walkway(g: &mut Geometry, deck: &Deck, all: &[Deck], palette: &Palette, heads: &[StairHead]) {
    let (z, w, deck) = (deck.z, nd_sim::junctions::FOOTBRIDGE_WIDTH, &deck.plan);
    if deck.pts.len() < 2 {
        return;
    }
    let concrete = mul(palette.concrete(0), 0.9);
    let up = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let legs = deck.legs();
    // The deck: its top, sides and underside between the two edges.
    for &[l0, l1, r1, r0] in &legs {
        let c = rgba(concrete);
        g.part(Surface::Concrete).quad_facing([up(l0, z), up(l1, z), up(r1, z), up(r0, z)], Vec3::Y, c);
        g.part(Surface::Concrete).quad_facing([up(l0, z - DECK_DEPTH), up(r0, z - DECK_DEPTH), up(r1, z - DECK_DEPTH), up(l1, z - DECK_DEPTH)], -Vec3::Y, c);
        let d = (l1 - l0).normalize_or_zero();
        let out_l = Vec3::new(d.y, 0.0, -d.x);
        g.part(Surface::Concrete).quad_facing([up(l0, z - DECK_DEPTH), up(l1, z - DECK_DEPTH), up(l1, z), up(l0, z)], out_l, c);
        g.part(Surface::Concrete).quad_facing([up(r0, z - DECK_DEPTH), up(r1, z - DECK_DEPTH), up(r1, z), up(r0, z)], -out_l, c);
    }
    // Its free ends, square.
    let ends: Vec<[Vec2; 2]> = if deck.closed { Vec::new() } else { vec![[legs[0][0], legs[0][3]], [legs[legs.len() - 1][1], legs[legs.len() - 1][2]]] };
    let outward = |i: usize| {
        let n = deck.pts.len();
        if i == 0 { deck.pts[0] - deck.pts[1] } else { deck.pts[n - 1] - deck.pts[n - 2] }.normalize_or_zero()
    };
    for (i, [l, r]) in ends.iter().enumerate() {
        let d = outward(i);
        g.part(Surface::Concrete).quad_facing([up(*l, z - DECK_DEPTH), up(*r, z - DECK_DEPTH), up(*r, z), up(*l, z)], Vec3::new(d.x, 0.0, d.y), rgba(concrete));
    }
    // The paving on top.
    let (pave_l, pave_r) = (deck.beside(-(w - 0.3) * 0.5), deck.beside((w - 0.3) * 0.5));
    for i in 1..pave_l.len() {
        let y = z + nd_sim::walk::DECK_PAVING;
        g.part(Surface::Paving).quad_facing([up(pave_l[i - 1], y), up(pave_l[i], y), up(pave_r[i], y), up(pave_r[i - 1], y)], Vec3::Y, rgba(mul(concrete, 1.15)));
    }
    let rail = |g: &mut Geometry, a: Vec2, b: Vec2, stops: bool| {
        let others = all.iter().filter(|o| !std::ptr::eq(&o.plan, deck));
        balustrade(g, a, b, z, taken(a, b, z, others, heads), stops, palette);
    };
    for s in [-1.0f32, 1.0] {
        for e in deck.beside(s * (w * 0.5 - 0.06)).windows(2) {
            let (a, b) = (e[0], e[1]);
            g.part(Surface::Glow).beam(up(a, z - DECK_DEPTH + 0.05), up(b, z - DECK_DEPTH + 0.05), 0.07, rgba(palette.footbridge_neon));
            rail(g, a, b, false);
        }
    }
    // [r19-photo] A free end is railed across (people stood at the open end
    // of a deck six meters up).
    for (i, [l, r]) in ends.iter().enumerate().filter(|(i, _)| deck.railed[*i]) {
        let (d, across) = (outward(i), (*r - *l).normalize_or_zero());
        let (a, b) = (*l + across * 0.06 - d * 0.06, *r - across * 0.06 - d * 0.06);
        rail(g, a, b, true);
    }
}

/// [r45-crowd] What there is to stand on as drawn, on and around the
/// footbridges: every flat enough triangle, by square meter.
#[cfg(any(test, feature = "probes"))]
pub struct DrawnFloors(std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>>);

#[cfg(any(test, feature = "probes"))]
impl DrawnFloors {
    pub fn of(w: &World) -> Self {
        let palette = Palette::default();
        let mut drawn = footbridges(w, &palette);
        crate::terrain::viaducts(w, &mut drawn, palette.concrete(0), palette.steel);
        let mut floors: std::collections::HashMap<(i32, i32), Vec<[Vec3; 3]>> = std::collections::HashMap::new();
        for (_, m) in drawn.iter().filter(|(s, _)| !matches!(s, Surface::Glass | Surface::Glow)) {
            for t in m.indices.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
                if n.y.abs() < 0.7 {
                    continue;
                }
                let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
                for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                    for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                        floors.entry((x, z)).or_default().push(v);
                    }
                }
            }
        }
        Self(floors)
    }

    /// The floor at `p` for someone whose feet are at about height `h`.
    pub fn at(&self, p: Vec2, h: f32) -> Option<f32> {
        self.0.get(&(p.x.floor() as i32, p.y.floor() as i32)).into_iter().flatten().filter_map(|&[a, b, c]| {
            let f = |v: Vec3| Vec2::new(v.x, v.z);
            let whole = (f(b) - f(a)).perp_dot(f(c) - f(a));
            let (u, v) = ((p - f(a)).perp_dot(f(c) - f(a)) / whole, (f(b) - f(a)).perp_dot(p - f(a)) / whole);
            (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001).then(|| a.y + (b.y - a.y) * u + (c.y - a.y) * v).filter(|y| *y < h + 0.4)
        }).reduce(f32::max)
    }
}

/// [r45-crowd] Do the feet meet the floor? Every leg of the walks over `w`'s
/// footbridges, all along it and from side to side, on foot and wheeling a
/// bike: how many places were looked at, and those where what is drawn is more
/// than 3 cm from the feet (where they are, how far over it: below 0 under
/// it, and the walk nodes of the leg).
#[cfg(any(test, feature = "probes"))]
pub fn feet_off_the_bridges(w: &World) -> (usize, Vec<(Vec3, f32, (u32, u32))>) {
    use nd_sim::citizens::TravelMode;
    const NEAR: f32 = 0.03;
    let floors = DrawnFloors::of(w);
    let (mut looked, mut off) = (0, Vec::new());
    for &(m, n) in &w.walk.raised {
        let path = [w.walk.nodes[m as usize].pos, w.walk.nodes[n as usize].pos];
        let run = path[0].distance(path[1]);
        let along = (path[1] - path[0]).normalize_or_zero();
        let aside = w.walk.floors.room_on_leg(path[0], path[1]).unwrap_or(0.0);
        // (Down on the sidewalk its paving is the last step.)
        let sidewalk = path.iter().map(|&p| w.footing_on(TravelMode::Walk, &path, 1, p).height().unwrap_or(f32::MIN)).fold(f32::MAX, f32::min);
        let foot = w.walk.nodes[m as usize].level.min(w.walk.nodes[n as usize].level) == 0.0;
        for mode in [TravelMode::Walk, TravelMode::Bike] {
            for k in 0..=(run / 0.05) as usize {
                for side in [-aside, 0.0, aside] {
                    let p = path[0] + along * (k as f32 * 0.05).min(run) + along.perp() * side;
                    looked += 1;
                    let Some(h) = w.footing_on(mode, &path, 1, p).height() else {
                        off.push((Vec3::new(p.x, f32::NAN, p.y), f32::NAN, (m, n)));
                        continue;
                    };
                    // The floors within a few centimeters: over the edge of
                    // a step the foot is on its way from one to the next.
                    let near = [Vec2::ZERO, along, along.perp(), -along, -along.perp()].map(|d| floors.at(p + d * NEAR, h).unwrap_or(f32::MIN).max(if foot { sidewalk } else { f32::MIN }));
                    let (lo, hi) = near.into_iter().filter(|y| *y > f32::MIN).fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
                    let d = if lo > hi { f32::INFINITY } else { h - h.clamp(lo, hi) };
                    if d.abs() > NEAR {
                        off.push((Vec3::new(p.x, h, p.y), d, (m, n)));
                    }
                }
            }
        }
    }
    (looked, off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::junctions::CrossingUpgrade;
    use nd_sim::{LandUse, WorldConfig};

    /// Every step of a flight has its dark strip at its front edge. (It lay
    /// against the next riser, and of bare metal it mirrored every lamp: a row
    /// of bright slits up the stairs at night.)
    #[test]
    fn a_steps_strip_is_at_its_front_edge() {
        let fl = Flight { a: Vec2::ZERO, za: 4.2, b: Vec2::new(7.2, 0.0), zb: 0.0 };
        let mut g = Geometry::default();
        flight(&mut g, &fl, 3.0, DECK_DEPTH, false, &Palette::default());
        let strips: Vec<[f32; 3]> = g.iter().flat_map(|(_, m)| m.positions.iter().zip(&m.colors).filter(|(_, c)| **c == STRIP).map(|(p, _)| *p)).collect();
        let (n, _, t) = fl.steps();
        assert_eq!(strips.len(), 4 * (n - 1), "a strip on each step");
        for p in &strips {
            let to_edge = t - p[0] % t;
            assert!(to_edge < 0.065, "{to_edge} m from the front edge");
            // On its own step, not the next one.
            let middle = p[0] - p[0] % t + t * 0.5;
            assert!((p[1] - fl.height(Vec2::new(middle, p[2]))).abs() < 0.01, "{p:?}");
        }
    }

    /// [r45-crowd] Whoever walks (or wheels a bike) over a footbridge has
    /// their feet on what is drawn: on every kind of stairs, on the decks and
    /// corner decks around a junction, on to a raised path, and where the two
    /// sidewalks lie at different heights.
    #[test]
    fn feet_are_on_the_decks_and_steps_as_drawn() {
        use nd_sim::testkit::TestCity;
        use nd_sim::walk::{CrossingKind, StairKind};
        let v = Vec2::new;
        let bridge = |w: &mut World, near: Vec2| {
            let k = (0..w.walk.crossings.len()).filter(|k| !w.walk.crossings[*k].closed).min_by(|a, b| w.walk.crossings[*a].mid.distance(near).total_cmp(&w.walk.crossings[*b].mid.distance(near))).expect("a crossing");
            w.set_crossing_upgrade(k as u32, CrossingUpgrade::Footbridge)
        };
        let block = |hills: bool, length: f32| {
            let mut w = if hills { TestCity::new() } else { TestCity::flat() }.quiet().treasury(1.0e7).build();
            w.add_road(&[v(-200.0, 0.0), v(200.0, 0.0)], 1, 1);
            w.add_road(&[v(0.0, -120.0), v(0.0, 120.0)], 1, 1);
            w.add_road(&[v(length, -120.0), v(length, 120.0)], 1, 1);
            w
        };
        let mut kinds = std::collections::HashSet::new();
        let mut check = |w: &World, what: &str| {
            assert!(!w.walk.footbridges.is_empty(), "{what}");
            kinds.extend(w.walk.footbridges.iter().flat_map(|f| f.stairs.iter().enumerate().filter(|(i, _)| !f.joined[*i]).map(|(_, s)| s.kind)));
            let (looked, off) = feet_off_the_bridges(w);
            let worst = off.iter().map(|o| o.1.abs()).fold(0.0f32, f32::max);
            assert!(looked > 500 && off.is_empty(), "{what}: {} of {looked} off, the worst {worst} m: {:?}", off.len(), &off[..off.len().min(6)]);
        };
        for hills in [false, true] {
            for (length, what) in [(120.0, "a straight flight"), (31.0, "a switchback"), (26.0, "a spiral")] {
                let mut w = block(hills, length);
                bridge(&mut w, v(9.0, 0.0)).expect("room for a bridge");
                check(&w, &format!("{what}, hills {hills}"));
            }
            // All around the junction: decks joined at the corners.
            let mut w = block(hills, 120.0);
            for near in [v(9.0, 0.0), v(0.0, 9.0), v(-9.0, 0.0), v(0.0, -9.0)] {
                bridge(&mut w, near).expect("room for a bridge");
            }
            assert!(!w.walk.footbridge_links.is_empty(), "corner decks");
            check(&w, &format!("around a junction, hills {hills}"));
        }
        // Where two streets meet at a sharp angle the ends of their bridges
        // cross, and the deck turns back on itself.
        let mut sharp = 0;
        for (dx, dy) in [(160.0, 60.0), (150.0, 90.0), (130.0, 110.0)] {
            let mut w = TestCity::flat().quiet().treasury(1.0e7).build();
            w.add_road(&[v(-200.0, 0.0), v(200.0, 0.0)], 1, 1);
            w.add_road(&[v(-dx, -dy), v(dx, dy)], 1, 1);
            let d = v(dx, dy).normalize() * 12.0;
            // (Not every arm has room for one.)
            let built = [v(12.0, 0.0), d, v(-12.0, 0.0), -d].into_iter().filter(|near| bridge(&mut w, *near).is_ok()).count();
            assert!(built >= 2, "{built} bridges");
            sharp += decks(&w).len() - w.walk.deck_runs().len();
            check(&w, &format!("streets at {:.0} degrees", (dy / dx).atan().to_degrees()));
        }
        assert!(sharp > 0, "a deck that turns back on itself");
        // On to a path up on its own deck.
        let mut w = TestCity::flat().quiet().treasury(1.0e7).build();
        w.add_road(&[v(-200.0, 0.0), v(200.0, 0.0)], 1, 1);
        w.add_road(&[v(-200.0, -160.0), v(200.0, -160.0)], 1, 1);
        w.project = None;
        let points = vec![v(0.0, 0.0), v(0.0, -24.0), v(0.0, -120.0), v(0.0, -160.0)];
        w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: nd_sim::roads::RoadKind::Path, elevation: vec![0.0, 6.0, 6.0, 0.0], car_only: None });
        w.try_implement().expect("the raised path is built");
        let cr = w.walk.crossings.iter().position(|c| c.kind == CrossingKind::Zebra && c.mid.length() < 3.0).expect("the path's zebra");
        w.set_crossing_upgrade(cr as u32, CrossingUpgrade::Footbridge).unwrap();
        assert!(w.walk.footbridges[0].path_join.is_some());
        check(&w, "on to a raised path");
        assert!([StairKind::Straight, StairKind::Switchback, StairKind::Spiral].iter().all(|k| kinds.contains(k)), "{kinds:?}");
    }

    /// The same for every footbridge of real cities:
    /// `ND_SAVES=folder/a.ron,folder/b.ron`. (One place in five thousand may
    /// be off: where a steep street or a steep raised path meets a bridge.)
    #[test]
    #[ignore = "needs a folder of saves"]
    fn feet_are_on_the_footbridges_of_real_cities() {
        let list = std::env::var("ND_SAVES").expect("ND_SAVES=folder/a.ron,folder/b.ron");
        for path in list.split(',') {
            let w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let (looked, off) = feet_off_the_bridges(&w);
            println!("{path}: {} footbridges, {looked} places looked at, {} more than 3 cm off", w.walk.footbridges.len(), off.len());
            assert!(off.len() * 5_000 <= looked, "{path}: {} of {looked} off: {:?}", off.len(), &off[..off.len().min(6)]);
        }
    }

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
            let g = generate_street(&StreetInput { roads: &w.roads, net: &w.traffic.net, land_value: &w.land_value, palette: &pal, seed: 1, heights: &[], inner: &[], layer: StreetLayer::Surface, closed, joined_ramps: &[], keep_clear: &[], midblock: &w.midblock_zebras(), floors: None });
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
            w.lay_walk_floors();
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
