//! A building site. Drawn in place of the finished style while the sim's
//! `Construction` is in progress: hoarding around the lot with a gate, a
//! concrete raft, the footprint rising floor by floor in bare concrete with
//! scaffolding climbing beside it, a tower crane on the taller jobs, and the
//! clutter of pallets, a site cabin and a mixer truck. The crew are the
//! site's own people, drawn by the renderer (`Geometry::footholds`).

use super::kit::hoarding;
use super::parts::*;
use super::{Ctx, Extras, Face, Frame};
use crate::people::{Duty, StandIn, Stance};
use crate::surface::{Geometry, Surface::*};
use glam::{Vec2, Vec3};
use nd_sim::zoning::{point_in_polygon, polygon_area};
use nd_sim::LandUse;
use rand::Rng;

use super::kit::HOARDING_H;

/// A stream of its own for one block of a site, so the blocks whose draw
/// counts change with progress (the structure, the crane, the stacks that
/// thin out) never shift what the others draw: the yard keeps its cabin,
/// truck and heaps where they were from one rebuild to the next.
fn sub(c: &Ctx, salt: u64) -> nd_sim::SimRng {
    nd_sim::rng_for(c.seed, 0x517E_0000 + salt)
}

/// Draw the site at `progress` in `0..1`. [r14-builders] With its builder's vehicles by the gate: the
/// van in the builder's colors (`Extras::site_builder.0`), and for a firm in
/// town (`.1`) its own truck with a load on the back. [r46-estates] Of a site
/// that is coming down only the frame: the wreckers have the yard.
pub fn construction_site_by(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, progress: f32, extras: &Extras) {
    if extras.demolition.is_some() {
        return bare_frame(g, c, rng);
    }
    construction_site_of(g, c, rng, progress, None, &[], extras.site_builder);
}

/// [r46-estates] What stands of a site given up half way: the raft on the
/// churned earth, and the frame with its floors closed. (It came down as the
/// finished building, balconies, shop signs, garden and all.)
fn bare_frame(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let concrete = mul(pick(rng, &c.palette.concrete), 0.85);
    ground(g, &c.frame, Dirt, &c.lot_poly, 0.02, c.palette.dirt);
    if c.poly.len() >= 3 {
        raft(g, c);
        if c.land_use != LandUse::Park {
            // (A hair over: the last floor is closed too.)
            raise_frame(g, c, c.height() + 0.01, concrete);
        }
    }
}

/// The raft an ordinary building stands on.
fn raft(g: &mut Geometry, c: &Ctx) {
    extrude(g, &c.frame, Concrete, &c.poly, 0.0, 0.35, mul(c.palette.concrete(0), 0.7));
}

/// Its frame, `built` meters of it up. Returns the height of the floor being
/// worked on.
fn raise_frame(g: &mut Geometry, c: &Ctx, built: f32, concrete: [f32; 3]) -> f32 {
    let fh = c.fh();
    let floors = if fh > 0.0 { (built / fh).floor() as i32 } else { 0 };
    structure(g, c, &mut sub(c, 1), &c.poly, built, floors, fh, concrete, mul(concrete, 1.15), mul(c.palette.steel, 0.9))
}

/// [K39] A site whose building goes up in its own shape: `shell` is the
/// finished building (a Capsule dome, pill tower or saucer stack), cut off
/// at the height the work has reached (the way a demolition cuts it
/// down), lights out, a raw deck with starter bars on the cut while the
/// work goes on, the crane over it; its lawns, paths and trees go in last.
/// Not a box that turns into domes on the day it is finished.
/// [r42-density] `shafts`: the outlines of the towers standing on a podium
/// that fills the lot (none: an ordinary building). The crane stands on the
/// podium beside the first and each tower has a deck of its own.
pub fn shaped_site(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, progress: f32, shell: Geometry, shafts: &[Vec<Vec2>]) {
    construction_site_of(g, c, rng, progress, Some(shell), shafts, None);
}

/// [r42-density] The points of a cut by the tower they belong to, when all
/// of them lie at `shafts`; together otherwise (one mass, or the podium).
fn by_shaft(points: Vec<Vec2>, shafts: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    // (With what hangs on a tower's walls.)
    let around: Vec<Vec<Vec2>> = shafts.iter().map(|s| offset_poly(s, -1.6)).collect();
    let mut out = vec![Vec::new(); shafts.len()];
    for p in &points {
        match around.iter().position(|s| point_in_polygon(*p, s)) {
            Some(i) => out[i].push(*p),
            None => return vec![points],
        }
    }
    out
}

/// Progress past which a shaped site's grounds (lawn, paths, trees) are
/// laid: the landscaping is the last job.
const LANDSCAPE_FROM: f32 = 0.93;

fn construction_site_of(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, progress: f32, shell: Option<Geometry>, shafts: &[Vec<Vec2>], builder: Option<([f32; 3], bool)>) {
    let f = &c.frame;
    let pal = c.palette;
    let progress = progress.clamp(0.0, 1.0);
    let landscaping = c.land_use == LandUse::Park;
    let fh = c.fh();
    let shell_top = shell.as_ref().map(|s| s.parts.iter().flat_map(|m| m.positions.iter().map(|p| p[1])).fold(0.0f32, f32::max));
    let height = if landscaping { 0.0 } else { shell_top.unwrap_or(c.height()) };
    // The structure goes up over the middle of the job: groundworks first,
    // fit-out last.
    let built = if landscaping { 0.0 } else { (((progress - 0.08) / 0.84).clamp(0.0, 1.0) * height).min(height) };
    let floors_done = if fh > 0.0 { (built / fh).floor() as i32 } else { 0 };
    let slab_top = floors_done as f32 * fh;
    let concrete = mul(pick(rng, &pal.concrete), 0.85);
    let steel = mul(pal.steel, 0.9);

    // Bare earth across the lot, churned to mud by the tracks.
    ground(g, f, Dirt, &c.lot_poly, 0.02, pal.dirt);
    for _ in 0..rng.random_range(2..5) {
        if let Some(p) = c.random_inside(rng, 1.0) {
            let patch = fit_inside(c, &ngon(p.x, p.y, rng.random_range(2.0..4.5), 7, rng.random_range(0.0..1.0)));
            ground(g, f, Dirt, &patch, 0.04, pal.gravel);
        }
    }

    let front = site_perimeter(g, c, rng);

    // The raft, and the structure on it.
    let poly = &c.poly;
    // [r25-quickfix] PT31-19: a job too low or too tight for a tower crane
    // (`tower_crane` says) gets a mobile crane.
    let mut mobile = false;
    // The decks being worked, and how high.
    let mut decks: Vec<(Vec<Vec2>, f32)> = Vec::new();
    if let Some(mut shell) = shell {
        // [K39] The building's own shape up to the cut.
        if progress < LANDSCAPE_FROM {
            for s in [Foliage, Leaves, Paving] {
                *shell.part(s) = Default::default();
            }
            shell.trees.clear();
        }
        let share = ((progress - 0.08) / 0.84).clamp(0.0, 1.0);
        if share < 1.0 {
            let cut = built.max(0.0);
            let points: Vec<Vec2> = clip_above(&mut shell, cut).iter().map(|p| f.to_local(*p)).collect();
            for points in by_shaft(points, shafts) {
                let hull = convex_hull(&points);
                if hull.len() >= 3 && polygon_area(&hull).abs() > 6.0 && inradius(&hull) > 0.8 && poly_inside(c, &hull) {
                    // The deck being worked: a raw slab, starter bars around it.
                    broken_top(g, c, &hull, cut, concrete);
                    if cut > 0.6 {
                        decks.push((hull, cut));
                    }
                }
            }
        }
        lights_out(&mut shell);
        for (k, m) in shell.parts.iter().enumerate() {
            g.parts[k].append(m);
        }
        g.trees.append(&mut shell.trees);
        if height >= 18.0 && progress > 0.06 && progress < 0.98 {
            mobile = !tower_crane(g, c, &mut sub(c, 3), shafts.first().unwrap_or(poly), built, height);
        }
    } else if poly.len() >= 3 {
        raft(g, c);
        if !landscaping {
            decks.push((poly.clone(), raise_frame(g, c, built, concrete)));
            if progress > 0.02 && progress < 0.97 && built > 0.3 {
                scaffolding(g, c, &mut sub(c, 2), poly, (built + 2.5).min(height + 1.5), steel);
            }
            if c.floors >= 6 && progress > 0.06 && progress < 0.98 {
                mobile = !tower_crane(g, c, &mut sub(c, 3), poly, built, height);
            }
        } else {
            // Landscaping: the raft is a plaza base; spoil heaps around it.
            for k in 0..3 {
                let rng = &mut sub(c, 10 + k);
                if let Some(p) = c.random_inside(rng, 1.5) {
                    let r = rng.random_range(1.5..3.0);
                    spoil_heap(g, c, rng, p, r);
                }
            }
        }
    }

    // Site clutter: everything stays off the footprint and inside the fence.
    // (A podium leaves no yard at all.)
    let keep_out = if shafts.is_empty() { offset_poly(poly, -1.2) } else { c.lot_poly.clone() };
    let clear = |p: Vec2| c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.4 && !(keep_out.len() >= 3 && point_in_polygon(p, &keep_out));
    let yard_front = front.out * -1.0;
    // [r23-islands] Harvey's flag 2 of 2026-11-30: a site no road reaches
    // gets no lorries; what it has came over on the works barge.
    let water = c.by_water;
    // Where the slab or raft is free to stand things on, and how high:
    // an island lot is often all footprint, so its stacks, crew and crane
    // stand on the deck being worked.
    let deck_y = if floors_done > 0 && shell_top.is_none() { slab_top + 0.35 } else { 0.35 };
    let decked = water && poly.len() >= 3 && !landscaping && (shell_top.is_none() || built < 0.5);
    let on_deck = |rng: &mut nd_sim::SimRng| -> Option<Vec2> { if decked { random_in_poly(rng, poly, 1.0) } else { None } };
    // Cabin and mixer by the gate.
    let cabin_at = front.at(-front.len * 0.32, -3.6);
    if clear(cabin_at) && clear(cabin_at + yard_front * 1.6) {
        site_cabin(g, c, &mut sub(c, 4), cabin_at, front.yaw());
    }
    let truck_at = front.at(front.len * 0.22, -5.2);
    if !water && !c.idle && progress < 0.97 && clear(truck_at) && clear(truck_at + front.tangent * 3.5) && clear(truck_at - front.tangent * 3.5) {
        let rng = &mut sub(c, 5);
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        mixer_truck(g, c, rng, truck_at, front.yaw() + std::f32::consts::FRAC_PI_2 * side);
    }
    let loo = front.at(front.len * 0.42, -2.2);
    if clear(loo) {
        f.bx(g, Matte, loo.x, 1.15, loo.y, Vec3::new(1.1, 2.3, 1.1), [0.12, 0.30, 0.55]);
    }
    // [r14-builders] The builder's van parked inside the gate in its
    // colors, and a firm in town's own truck with a load on the back.
    if let Some((paint, local)) = builder.filter(|_| progress < 0.99 && !water) {
        let yaw = front.yaw();
        let along = front.tangent;
        let fits = |p: Vec2, half: f32| clear(p) && clear(p + along * half) && clear(p - along * half);
        let spots = [front.at(-front.len * 0.05, -2.8), front.at(front.len * 0.05, -3.2), front.at(-front.len * 0.18, -2.8), front.at(0.0, -6.5)];
        if let Some(p) = spots.iter().copied().find(|p| fits(*p, 2.8)) {
            builder_van(g, c, &mut sub(c, 7), p, yaw, paint);
        }
        if local {
            let lorry_spots = [front.at(-front.len * 0.1, -7.6), front.at(front.len * 0.08, -8.0), front.at(0.0, -10.5)];
            if let Some(p) = lorry_spots.iter().copied().find(|p| fits(*p, 5.2)) {
                builder_lorry(g, c, &mut sub(c, 8), p, yaw, paint);
            }
        }
    }
    // Stacks of materials, fewer as they are built in.
    let stacks = (2.0 + 5.0 * (1.0 - progress)).round() as i32 + c.floors as i32 / 8;
    for k in 0..stacks.max(0) {
        let rng = &mut sub(c, 100 + k as u64);
        let Some(p) = c.random_inside(rng, 2.0) else { continue };
        let (p, y) = if clear(p) {
            (p, 0.0)
        } else if let Some(q) = on_deck(rng) {
            (q, deck_y)
        } else {
            continue;
        };
        let yaw = rng.random_range(-0.4..0.4);
        // [r14-materials] The site's real pile when it has one.
        let good = c.pile.get(k as usize % c.pile.len().max(1)).copied();
        lifted(g, y, |g| match good {
            Some(good) => material_pile(g, c, rng, p, yaw, good),
            None => material_stack(g, c, rng, p, yaw),
        });
    }
    if progress < 0.5 {
        for k in 0..sub(c, 6).random_range(1..3) {
            let rng = &mut sub(c, 200 + k as u64);
            if let Some(p) = c.random_inside(rng, 2.0) {
                if clear(p) {
                    let r = rng.random_range(1.2..2.4);
                    spoil_heap(g, c, rng, p, r);
                }
            }
        }
    }

    // [r23-islands] A crawler crane brought over on the barge for a
    // low-rise island job (a tower crane stands on the tall ones).
    if (mobile || (water && !landscaping && c.floors < 6 && shell_top.is_none_or(|h| h < 18.0) && progress > 0.02 && progress < 0.97)) && poly.len() >= 3 {
        crawler_site_crane(g, c, &clear, poly, built, deck_y);
    }

    // [r46-estates] Nobody walks where nothing is being built.
    if c.idle {
        overgrown(g, c, &clear);
        return;
    }
    // [r45-people] Where the crew can stand, on the deck being worked and in
    // the yard by turns: the renderer stands the site's own people there
    // (`machine_select::crew_spots`). (It was a crew of boxes, there day and
    // night whoever was at work.)
    for k in 0..12 {
        let deck = decks.get(k as usize % decks.len().max(1));
        let up = deck.and_then(|(poly, y)| foothold(g, f, random_in_poly(&mut sub(c, 300 + k), poly, 1.2)?, y - 0.4..y + 0.4));
        let down = c.random_inside(&mut sub(c, 320 + k), 1.2).and_then(|p| foothold(g, f, p, YARD));
        for p in up.into_iter().chain(down) {
            if g.footholds.iter().all(|q| q.distance(p) > 1.0) {
                g.footholds.push(p);
            }
        }
    }
}

/// How high a site's yard lies: the earth, a plaza or the raft.
const YARD: std::ops::Range<f32> = 0.0..0.6;

/// [r45-people] Where someone stands at `at` (parcel coordinates) under the
/// open sky, as the site is drawn: on the highest thing over that spot, if
/// that is a floor of `height`, no crane stands there and nothing is within
/// reach of their elbows from their shins to over their helmet.
fn foothold(g: &Geometry, f: &Frame, at: Vec2, height: std::ops::Range<f32>) -> Option<Vec3> {
    const ELBOWS: f32 = 0.4;
    let at = f.to_world(at.x, at.y);
    let near = |t: &[Vec3; 3]| {
        let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        lo.x < at.x + ELBOWS && hi.x > at.x - ELBOWS && lo.z < at.y + ELBOWS && hi.z > at.y - ELBOWS
    };
    let faces = g.parts.iter().flat_map(|m| m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]))));
    let faces: Vec<[Vec3; 3]> = faces.filter(near).collect();
    let flat = |t: &[Vec3; 3]| t.map(|v| Vec2::new(v.x, v.z));
    let over = faces.iter().filter(|t| point_in_polygon(at, &flat(t))).map(|t| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        t[0].y + ((t[0].x - at.x) * n.x + (t[0].z - at.y) * n.z) / n.y
    });
    let y = over.filter(|y| y.is_finite()).max_by(f32::total_cmp).filter(|y| height.contains(y))?;
    let in_the_way = |t: &[Vec3; 3]| t.iter().any(|v| v.y > y + 0.25) && t.iter().any(|v| v.y < y + 2.0) && distance_to_boundary(at, &flat(t)) < ELBOWS;
    let free = g.cranes.iter().all(|c| c.pos.distance(at) > 2.2) && !faces.iter().any(in_the_way);
    free.then_some(Vec3::new(at.x, y, at.y))
}

/// [r23-islands] Draw `draw` raised by `y` (stacks on a slab).
fn lifted(g: &mut Geometry, y: f32, draw: impl FnOnce(&mut Geometry)) {
    if y.abs() < 1e-4 {
        draw(g);
        return;
    }
    let mut t = g.like();
    draw(&mut t);
    crate::terrain::raise_geometry(&mut t, y);
    g.append(&t);
}

/// [r23-islands] A crawler crane for a low-rise job, the kind a works
/// barge lands: beside the footprint where the yard has room, else on the
/// raft or the slab; its lattice boom leans over the work.
fn crawler_site_crane(g: &mut Geometry, c: &Ctx, clear: &impl Fn(Vec2) -> bool, poly: &[Vec2], built: f32, deck_y: f32) {
    let rng = &mut sub(c, 12);
    let centre = poly_center(poly);
    let mut spot: Option<(Vec2, f32)> = None;
    'faces: for face in c.faces(poly) {
        for d in [3.6f32, 5.0, 6.5] {
            let p = face.at(0.0, d);
            let yaw = face.tangent.y.atan2(face.tangent.x);
            if fits(c, p, yaw, clear) {
                spot = Some((p, 0.0));
                break 'faces;
            }
        }
    }
    let (p, y) = spot.unwrap_or_else(|| (random_in_poly(rng, poly, 2.5).unwrap_or(centre), deck_y));
    let to = if p.distance(centre) > 1.0 { (centre - p).normalize() } else { Vec2::new(rng.random_range(-1.0..1.0), rng.random_range(-1.0..1.0)).normalize_or(Vec2::X) };
    let yaw = to.y.atan2(to.x);
    let f = &c.frame;
    let body = c.palette.crane;
    let dark = mul(c.palette.steel, 0.4);
    let n = Vec2::new(-to.y, to.x);
    // A lot too narrow for its tracks and counterweight gets none.
    let corners = [to * 3.4 + n * 2.0, to * 3.4 - n * 2.0, -to * 3.4 + n * 2.0, -to * 3.4 - n * 2.0];
    if !corners.iter().all(|o| c.inside_local(p + *o)) {
        return;
    }
    for side in [-1.0f32, 1.0] {
        let q = p + n * side * 1.5;
        f.bx_yaw(g, Matte, q.x, y + 0.5, q.y, Vec3::new(5.2, 1.0, 0.9), dark, yaw);
    }
    f.bx_yaw(g, Metal, p.x, y + 1.15, p.y, Vec3::new(2.0, 0.3, 2.0), dark, yaw);
    let house = p - to * 0.6;
    f.bx_yaw(g, Matte, house.x, y + 2.0, house.y, Vec3::new(4.2, 1.5, 3.0), body, yaw);
    let cw = p - to * 2.9;
    f.bx_yaw(g, Matte, cw.x, y + 1.9, cw.y, Vec3::new(0.9, 1.4, 2.9), mul(c.palette.steel, 0.55), yaw);
    let cab = p + to * 1.2 + n * 1.0;
    f.bx_yaw(g, Matte, cab.x, y + 2.2, cab.y, Vec3::new(1.4, 1.6, 0.9), body, yaw);
    f.bx_yaw(g, Glass, cab.x + to.x * 0.5, y + 2.4, cab.y + to.y * 0.5, Vec3::new(0.5, 1.1, 0.85), c.palette.glass_dark, yaw);
    // The boom: a lattice (two chords and a web) from the house up over
    // the work.
    let foot = f.at2(p + to * 1.4, y + 2.4);
    let mut reach = (poly.iter().map(|q| (*q - p).dot(to)).fold(0.0f32, f32::max) * 0.7).clamp(6.0, 18.0);
    // The boom stays over the lot.
    while reach > 2.0 && !c.inside_local(p + to * (reach + 0.5)) {
        reach -= 0.5;
    }
    let top_y = (built + 9.0).max(y + 12.0);
    let tip = f.at2(p + to * reach, top_y);
    let steel = rgba(mul(body, 0.95));
    for side in [-0.45f32, 0.45] {
        let o = f.dir3(n) * side;
        g.part(Matte).tube(foot + o, tip + o * 0.4, 0.12, 5, steel);
    }
    let mid = foot.lerp(tip, 0.5);
    g.part(Matte).tube(foot, mid + Vec3::Y * 0.4, 0.07, 4, steel);
    // Hoist rope and hook block hanging over the work.
    let hook = Vec3::new(tip.x, built.max(y) + 2.5, tip.z);
    g.part(Metal).tube(tip, hook, 0.03, 4, rgba(DARK));
    g.part(Matte).boxed(hook, Vec3::new(0.4, 0.6, 0.3), f.yaw() + yaw, rgba(c.palette.hi_vis));
}

/// The building proper: solid shell up to the last complete floor, slabs
/// proud of it, and the floor under way as bare columns and rebar. Returns the
/// height of the floor being worked on.
#[allow(clippy::too_many_arguments)]
fn structure(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], built: f32, floors_done: i32, fh: f32, concrete: [f32; 3], pale: [f32; 3], steel: [f32; 3]) -> f32 {
    let f = &c.frame;
    let total = c.floors as i32;
    if built <= 0.35 {
        // Groundworks: starter bars and formwork lying about on the raft.
        for face in c.faces(poly) {
            if face.len < 2.0 {
                continue;
            }
            let n = (face.len / 1.6) as i32;
            for k in 0..n {
                let t = -face.len * 0.5 + (k as f32 + 0.5) * (face.len / n.max(1) as f32);
                face.bx(g, f, Rust, t, 0.35 + 0.45, -0.25, Vec3::new(0.04, 0.9, 0.04), c.palette.rust);
            }
        }
        return 0.35;
    }
    let slab_top = floors_done as f32 * fh;
    // Shell: finished floors, with dark openings where the windows will go.
    if slab_top > 0.4 {
        extrude(g, f, Concrete, poly, 0.35, slab_top, concrete);
        for face in c.faces(poly) {
            if face.len < 3.0 {
                continue;
            }
            let spacing = c.rules.window_spacing.max(2.0);
            let n = ((face.len - 1.2) / spacing).floor().max(1.0) as i32;
            let [ww, wh] = c.rules.window_size;
            for fl in 0..floors_done {
                let y = fl as f32 * fh + 0.35 + fh * 0.55;
                for k in 0..n {
                    let t = -face.len * 0.5 + 0.6 + spacing * 0.5 + k as f32 * spacing;
                    if t.abs() > face.len * 0.5 - ww * 0.6 {
                        continue;
                    }
                    // [r45-crew] An empty room behind it: black under the
                    // lintel, a little daylight on its floor. (It was painted
                    // metal: from a scaffold one saw a sheet full of scratches.)
                    let from = g.part(Concrete).positions.len();
                    face.decal(g, f, Concrete, t, y, 0.02, ww, wh.min(fh - 0.8), [0.012, 0.012, 0.014]);
                    let m = g.part(Concrete);
                    for i in from..m.positions.len() {
                        if m.positions[i][1] < y {
                            m.colors[i] = rgba(mul(concrete, 0.14));
                        }
                    }
                }
            }
        }
    }
    // Slabs standing a little proud, one per finished floor.
    for k in 1..=floors_done {
        cornice(g, c, poly, k as f32 * fh + 0.35, 0.28, 0.18, Concrete, pale);
    }
    // The floor under way: columns up to the next slab, partially poured.
    if floors_done < total {
        let y0 = slab_top + 0.35;
        let part = ((built - slab_top) / fh).clamp(0.0, 1.0);
        let y1 = y0 + (fh * part).max(0.6);
        pilotis(g, c, poly, y0, y1, 4.0, 0.45, Concrete, pale);
        // Formwork and rebar on the columns still to be poured.
        for face in c.faces(poly) {
            if face.len < 3.0 {
                continue;
            }
            let n = (face.len / 4.0).floor().max(1.0) as i32;
            for k in 0..=n {
                let t = (-face.len * 0.5 + k as f32 * (face.len / n as f32)).clamp(-face.len * 0.5 + 0.5, face.len * 0.5 - 0.5);
                face.bx(g, f, Rust, t, y1 + 0.45, -0.27, Vec3::new(0.05, 0.9, 0.05), c.palette.rust);
                if rng.random_bool(0.4) {
                    // Its boards stand a little over the pour.
                    face.bx(g, f, Wood, t, (y0 + y1) * 0.5 + 0.03, -0.27, Vec3::new(0.7, y1 - y0 + 0.06, 0.7), mul(c.palette.plywood, 0.9));
                }
            }
        }
        // A deck of formwork where the next slab goes, when the pour is near.
        if part > 0.7 {
            extrude(g, f, Wood, &offset_poly(poly, 0.1), y0 + fh - 0.1, y0 + fh + 0.05, mul(c.palette.plywood, 0.95));
            parapet(g, c, poly, y0 + fh + 0.05, 1.0, 0.06, Matte, steel);
        } else {
            // Edge protection on the top slab.
            parapet(g, c, poly, y0, 1.0, 0.06, Matte, steel);
        }
        // Props and loose kit on the slab.
        for _ in 0..rng.random_range(2..5) {
            if let Some(p) = random_in_poly(rng, poly, 0.8) {
                f.bx_yaw(g, Wood, p.x, y0 + 0.07, p.y, Vec3::new(1.2, 0.14, 1.0), c.palette.wood, rng.random_range(-0.5..0.5));
                f.bx(g, Concrete, p.x, y0 + 0.14 + 0.3, p.y, Vec3::new(1.0, 0.6, 0.8), pale);
            }
        }
        if part > 0.7 { y0 + fh + 0.05 } else { y0 }
    } else {
        // Topped out: roof slab, parapet edge still raw.
        extrude(g, f, Concrete, poly, slab_top + 0.35, slab_top + 0.6, pale);
        parapet(g, c, poly, slab_top + 0.6, 0.9, 0.25, Concrete, concrete);
        slab_top + 0.6
    }
}

/// [r46-estates] What comes up between the stacks once nobody walks there.
fn overgrown(g: &mut Geometry, c: &Ctx, clear: &impl Fn(Vec2) -> bool) {
    let rng = &mut sub(c, 400);
    for _ in 0..16 {
        if let Some(p) = c.random_inside(rng, 2.4).filter(|p| clear(*p)) {
            weeds(g, c, rng, &ngon(p.x, p.y, 1.8, 6, 0.0), 5);
        }
    }
}

/// Tube-and-plank scaffold around the footprint, climbing with the work.
fn scaffolding(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], top: f32, steel: [f32; 3]) {
    let f = &c.frame;
    let lift = 2.0;
    let lifts = (top / lift).floor().max(1.0) as i32;
    // Decks, transoms and rails only on the lifts being worked; below them
    // the scaffold is bare tube, which is what a tall site looks like and
    // keeps a thirty-floor shell from costing more than the building.
    let worked = 6;
    let d_in = 0.35;
    let d_out = 1.25;
    for face in c.faces(poly) {
        // A stream per face, its netting drawn first: the lifts above
        // change with every floor, the sheeting on a side does not.
        let rng = &mut nd_sim::rng_for(rng.random::<u64>(), 0x5CAF);
        let net = rng.random_bool(0.55);
        if face.len < 3.0 {
            continue;
        }
        // Skip a side where the scaffold would stand outside the fence.
        if !c.inside_local(face.at(-face.len * 0.5, d_out)) || !c.inside_local(face.at(face.len * 0.5, d_out)) || !c.inside_local(face.at(0.0, d_out)) {
            continue;
        }
        let bays = (face.len / 2.2).ceil().max(1.0) as i32;
        let step = face.len / bays as f32;
        for k in 0..=bays {
            let t = -face.len * 0.5 + k as f32 * step;
            for d in [d_in, d_out] {
                face.bx(g, f, Metal, t, top * 0.5, d, Vec3::new(0.09, top, 0.09), steel);
            }
            // Transoms between the two standards, every other bay, on the
            // working lifts.
            if k % 2 == 0 {
                for l in (lifts - worked + 1).max(1)..=lifts {
                    face.bx(g, f, Metal, t, l as f32 * lift, (d_in + d_out) * 0.5, Vec3::new(0.07, 0.07, d_out - d_in), steel);
                }
            }
        }
        for l in 1..=lifts {
            let y = l as f32 * lift;
            for d in [d_in, d_out] {
                face.bx(g, f, Metal, 0.0, y, d, Vec3::new(face.len, 0.07, 0.07), steel);
            }
            if l <= lifts - worked {
                continue; // bare tube below the working lifts
            }
            // The plank deck: one run per lift with one or two planks
            // missing, drawn as the runs between the gaps rather than a box
            // per plank (a tall site has hundreds of lifts of planking).
            let pw = step * 0.5;
            let gaps = rng.random_range(0..=2);
            let mut cuts: Vec<f32> = (0..gaps).map(|_| rng.random_range(-face.len * 0.45..face.len * 0.45)).collect();
            cuts.sort_by(|a, b| a.total_cmp(b));
            let mut start = -face.len * 0.5;
            for cut in cuts.iter().chain(std::iter::once(&(face.len * 0.5 + pw))) {
                let end = (cut - pw * 0.5).min(face.len * 0.5);
                if end - start > 0.3 {
                    face.bx(g, f, Wood, (start + end) * 0.5, y + 0.06, (d_in + d_out) * 0.5, Vec3::new(end - start, 0.05, d_out - d_in), mul(c.palette.wood, rng.random_range(0.85..1.1)));
                }
                start = cut + pw * 0.5;
            }
            face.bx(g, f, Metal, 0.0, y + 1.0, d_out, Vec3::new(face.len, 0.06, 0.06), steel);
            face.bx(g, f, Wood, 0.0, y + 0.18, d_out - 0.04, Vec3::new(face.len, 0.2, 0.03), mul(c.palette.wood, 0.9));
        }
        // Diagonal brace, and netting on some faces.
        let a = f.at2(face.at(-face.len * 0.5, d_out), 0.1);
        let b = f.at2(face.at((face.len * 0.5).min(-face.len * 0.5 + lift * 2.5), d_out), top.min(lift * 2.5));
        g.part(Metal).tube(a, b, 0.04, 5, rgba(steel));
        if net {
            netting(g, c, &face, d_out + 0.08, 0.25, top - lift, step);
        }
    }
}

/// [fix/buildings-ui] A demolition's siding: debris netting hung on a
/// light scaffold (standards every few meters, a ledger every three lifts)
/// around the footprint up to `top`, a side left open where the machine
/// works (`open`, its index in `c.faces(poly)`) and any side whose scaffold
/// would stand outside the fence. Far lighter than a building site's
/// scaffold: a tall tower coming down is mostly sheeting.
fn siding(g: &mut Geometry, c: &Ctx, poly: &[Vec2], top: f32, steel: [f32; 3], open: Option<usize>) {
    let f = &c.frame;
    let d = 1.0;
    for (fi, face) in c.faces(poly).into_iter().enumerate() {
        if face.len < 3.0 || open == Some(fi) {
            continue;
        }
        if !c.inside_local(face.at(-face.len * 0.5, d + 0.2)) || !c.inside_local(face.at(face.len * 0.5, d + 0.2)) || !c.inside_local(face.at(0.0, d + 0.2)) {
            continue;
        }
        let bays = (face.len / 4.0).ceil().max(1.0) as i32;
        for k in 0..=bays {
            let t = -face.len * 0.5 + k as f32 * face.len / bays as f32;
            face.bx(g, f, Metal, t, top * 0.5, d - 0.1, Vec3::new(0.1, top, 0.1), steel);
        }
        let mut y = 6.0;
        while y < top {
            face.bx(g, f, Metal, 0.0, y, d - 0.1, Vec3::new(face.len, 0.08, 0.08), steel);
            y += 6.0;
        }
        netting(g, c, &face, d + 0.02, 0.25, top, face.len / bays as f32);
    }
}

/// Stories of netting, meters: two scaffold lifts, tie line to tie line.
const NET_ROW: f32 = 4.0;
/// How far down from the top of the work a side is netted all along.
const NET_WORKED: f32 = 12.0;
/// Of the rest of a side, how much is still netted.
const NET_LEFT: f64 = 0.16;

/// [r20-scene] (PD4) [r43-color] Debris netting on one side of a scaffold,
/// `d` out from `face`, from `y0` up to `y1`, in the contractor's one color
/// (`Ctx::net`): see-through mesh ([`Net`]), hung in drops a bay wide
/// (`bay`) and two lifts high, tied to a grid that stands still while the
/// work climbs. Where the work is (the top [`NET_WORKED`]) nearly every drop
/// hangs; further down only pieces a few bays wide are left ([`NET_LEFT`]),
/// the bare tube and the building showing between them. (It was a sheet from
/// the ground to the roof in a tarp's blue or orange: a colored wall the size
/// of the building, the loudest thing in the city from any distance.) Each
/// drop is a shade of its own, bleached by its months in the sun, dusty along
/// its lower hem, denser where it laps over the next one, bellied out between
/// its ties; one in nine is rolled up half way. The picks are hashes of the
/// site, the side and the drop: no draws from the site's random stream.
#[allow(clippy::too_many_arguments)]
pub(super) fn netting(g: &mut Geometry, c: &Ctx, face: &Face, d: f32, y0: f32, y1: f32, bay: f32) {
    if y1 - y0 < 1.0 || face.len < 1.0 {
        return;
    }
    let f = &c.frame;
    let out = f.dir3(face.out);
    let drops = (face.len / bay.max(1.0)).round().max(1.0) as i32;
    let w = face.len / drops as f32;
    let rows = ((y1 - y0) / NET_ROW).ceil().max(1.0) as i32;
    let key = crate::hash::hash2(c.seed ^ 0x4E77, (face.mid().x * 8.0) as i64 as u64 ^ ((face.mid().y * 8.0) as i64 as u64).rotate_left(29));
    let roll = |a: i32, b: i32, salt: u64| nd_sim::hash::unit(crate::hash::hash2(key ^ salt, a as u64 ^ (b as u64) << 20));
    let sheet = g.part(Net);
    for r in 0..rows {
        let (ya, yb) = (y0 + r as f32 * NET_ROW, (y0 + (r + 1) as f32 * NET_ROW).min(y1));
        let worked = y1 - yb < NET_WORKED;
        for k in 0..drops {
            // A piece left lower down: about four bays wide, a row or two high.
            let left = f64::from(roll((k + r % 2 * 2) / 4, r / 2, 0x1EF7)) < NET_LEFT && roll(k, r, 0x7E4) > 0.12;
            // [r46-estates] Where nobody mends it the wind has had a third of
            // the drops, and most of the rest hang in rags from their upper tie.
            let gone = c.idle && roll(k, r, 0x60E) < 0.36;
            if gone || !(left || worked && roll(k, r, 0x90D) > 0.1) || yb - ya < 0.5 {
                continue;
            }
            let torn = c.idle && roll(k, r, 0x70A) < 0.7;
            let rag = |i: i32| if torn { roll(k, r, 0xA0 + i as u64) } else { 0.0 };
            let ya = if roll(k, r, 0x4011) < 0.11 { (ya + yb) * 0.5 } else { ya };
            let lip = if k % 2 == 1 { 0.025 } else { 0.0 };
            let (t0, t1) = ((-face.len * 0.5 + k as f32 * w - lip * 2.4).max(-face.len * 0.5), (-face.len * 0.5 + (k + 1) as f32 * w + lip * 2.4).min(face.len * 0.5));
            let (tm, ym) = ((t0 + t1) * 0.5, (ya + yb) * 0.5);
            let col = mix(c.net, NET_BLEACH, if c.idle { 0.3 } else { 0.08 } + 0.3 * roll(k, r, 0xB1E));
            let col = mul(col, 0.86 + 0.2 * roll(k, r, 0x5AD) - if k % 2 == 0 { 0.0 } else { 0.06 });
            let (hem, thin) = (mix(col, NET_DUST, 0.4), 0.6 + 0.12 * roll(k, r, 0x741));
            // (along, up, bellied out, color, how dense)
            let p = |t: f32, y: f32, bulge: f32, col: [f32; 3], a: f32| (f.at2(face.at(t, d + lip + bulge), y), [col[0], col[1], col[2], a]);
            let grid = [
                [0, 1, 2].map(|i| {
                    // (A rag's lower edge: up to most of the drop gone, blown out.)
                    let (t, bulge, a) = [(t0, 0.0, 0.88), (tm, 0.03, thin + 0.14), (t1, 0.0, 0.88)][i as usize];
                    p(t, ya + rag(i) * 0.8 * (ym - ya), bulge + rag(i) * 0.55, hem, a)
                }),
                [p(t0, ym, 0.03, col, 0.84), p(tm, ym, 0.12 + rag(1) * 0.2, col, thin), p(t1, ym, 0.03, col, 0.84)],
                [p(t0, yb, 0.0, mul(col, 0.9), 0.88), p(tm, yb, 0.03, col, thin + 0.1), p(t1, yb, 0.0, mul(col, 0.9), 0.88)],
            ];
            for i in 0..2 {
                for j in 0..2 {
                    let q = [grid[i][j], grid[i][j + 1], grid[i + 1][j + 1], grid[i + 1][j]];
                    let at = sheet.positions.len();
                    sheet.quad_facing(q.map(|v| v.0), out, q[0].1);
                    // (`quad_facing` may turn the ring around.)
                    for n in at..sheet.positions.len() {
                        let v = Vec3::from(sheet.positions[n]);
                        sheet.colors[n] = q.iter().min_by(|a, b| a.0.distance_squared(v).total_cmp(&b.0.distance_squared(v))).map_or(q[0].1, |v| v.1);
                    }
                }
            }
        }
    }
}

/// What the sun turns netting toward, and the dust on its hem.
const NET_BLEACH: [f32; 3] = [0.46, 0.45, 0.42];
const NET_DUST: [f32; 3] = [0.26, 0.235, 0.2];

/// Paints tower cranes come in: the orange and red of the big rental
/// fleets, the classic yellow, and white. Picked per site from its seed.
const CRANE_PAINTS: [[f32; 3]; 4] = [[0.70, 0.29, 0.08], [0.48, 0.08, 0.06], [0.74, 0.56, 0.13], [0.74, 0.74, 0.70]];
/// Share of cranes carrying an LED billboard on the counter-jib.
const CRANE_BILLBOARD_CHANCE: f64 = 0.45;
/// Ad looks for the counter-jib billboards: background, lettering, logo.
/// Glow colors, so above 1 for the bright parts.
const CRANE_ADS: [([f32; 3], [f32; 3], [f32; 3]); 5] = [
    ([1.6, 0.10, 0.85], [2.2, 2.2, 2.2], [0.2, 1.6, 2.0]),
    ([0.10, 1.10, 1.70], [0.05, 0.05, 0.12], [2.2, 1.5, 0.2]),
    ([1.9, 0.55, 0.05], [2.3, 2.2, 2.0], [0.10, 0.10, 0.12]),
    ([0.08, 0.12, 0.85], [2.2, 1.9, 0.3], [2.0, 0.2, 0.4]),
    ([0.05, 0.05, 0.06], [0.3, 2.0, 0.9], [2.0, 2.0, 2.0]),
];

/// The paint of the tower crane on a site with this seed.
pub fn crane_paint(seed: u64) -> [f32; 3] {
    let mut rng = nd_sim::rng_for(seed, 91);
    let r: f32 = rng.random_range(0.0..1.0);
    // Orange and red are what most of the skyline flies; yellow and white less.
    let i = if r < 0.35 { 0 } else if r < 0.6 { 1 } else if r < 0.85 { 2 } else { 3 };
    CRANE_PAINTS[i]
}

/// The slewing head of a tower crane, handed to the renderer instead of
/// being baked into the site's mesh (see `Ctx::animated_cranes`) so it can turn:
/// the jib, counter-jib with its ballast and billboard, cab, tower top,
/// trolley and hook, drawn about the mast's axis with the jib along +x.
#[derive(Clone, Debug, PartialEq)]
pub struct CraneRig {
    /// Where the mast stands, world x/z.
    pub pos: Vec2,
    /// World heading of the jib as drawn (radians from +x towards +z): the
    /// rest heading the jib swings about.
    pub yaw: f32,
    /// The head, in mast coordinates; heights are above the lot pad.
    pub head: Geometry,
    /// The site's seed: the rhythm of its lifts.
    pub seed: u64,
    /// [r34-builders] Its sizes for the pick and the inspector: the slewing
    /// ring's height and the jib's and counter-jib's lengths (m), and the
    /// cab's middle in mast coordinates (its front left open for the
    /// renderer's clear glass: `TowerCrane::clear_cab`).
    pub mast_top: f32,
    pub jib: f32,
    pub counter: f32,
    pub cab: Vec3,
    /// [r34-builders] Its cab's front is open, for the renderer to glaze.
    pub glazed: bool,
}

/// Lift cycle of a working crane, in working minutes (`SimClock::work_minutes`).
pub const CRANE_LIFT_MINUTES: u64 = 12;
/// Furthest a crane swings from its rest heading, radians.
pub const CRANE_SLEW_RANGE: f32 = 1.2;

/// Where a crane's jib is aimed, relative to its rest heading, after
/// `work_minutes` of working time: a new heading for every lift, picked
/// from the site's seed and the lift's number, so every viewer sees the
/// same crane do the same thing, and nothing moves while work is off. The
/// renderer eases the jib towards it at a slow, capped rate.
pub fn crane_slew(seed: u64, work_minutes: u64) -> f32 {
    let lift = work_minutes / CRANE_LIFT_MINUTES;
    let mut rng = nd_sim::rng_for(seed ^ lift.wrapping_mul(0x9E37_79B9_7F4A_7C15), 92);
    // Mostly working over the slab, now and then a long swing to the
    // stacks by the gate.
    if rng.random_bool(0.2) {
        rng.random_range(-CRANE_SLEW_RANGE..CRANE_SLEW_RANGE)
    } else {
        rng.random_range(-0.45..0.45)
    }
}

/// An LED billboard standing on the counter-jib by the ballast, lit on
/// both faces: a bright ad (background, two lines of lettering and a logo)
/// in a dark frame. `center` and `along` are world (along the counter-jib).
fn crane_billboard(g: &mut Geometry, rng: &mut impl Rng, centre: Vec3, along: Vec3, w: f32, h: f32) {
    let across = Vec3::new(-along.z, 0.0, along.x);
    let (bg, ink, logo) = CRANE_ADS[rng.random_range(0..CRANE_ADS.len())];
    // Frame and the two posts it stands on.
    g.part(Matte).boxed(centre, Vec3::new(w + 0.3, h + 0.3, 0.3), along.z.atan2(along.x), rgba(DARK));
    for t in [-0.35f32, 0.35] {
        let p = centre + along * (t * w) - Vec3::Y * (h * 0.5 + 0.4);
        g.part(Matte).boxed(p, Vec3::new(0.2, 0.8, 0.2), 0.0, rgba(DARK));
    }
    let lines = [rng.random_range(0.45f32..0.62), rng.random_range(0.3f32..0.5)];
    for side in [-1.0f32, 1.0] {
        let facing = across * side;
        let face = |u: f32, v: f32| centre + facing * 0.17 + along * u + Vec3::Y * v;
        // Mirrored on the far face, so the copy reads left to right there too.
        let a = along * side;
        g.part(Glow).decal(face(0.0, 0.0), a, Vec3::Y, w * 0.96, h * 0.92, facing, rgba(bg));
        let lift = facing * 0.02;
        for (k, len) in lines.iter().enumerate() {
            let lw = w * len;
            let u = (-w * 0.42 + lw * 0.5) * side;
            g.part(Glow).decal(face(u, h * (0.16 - 0.3 * k as f32)) + lift, a, Vec3::Y, lw, h * 0.16, facing, rgba(ink));
        }
        g.part(Glow).decal(face(w * 0.3 * side, 0.0) + lift, a, Vec3::Y, h * 0.55, h * 0.55, facing, rgba(logo));
    }
}

/// [r25-quickfix] PT31-19: the standard tower crane models' jib lengths
/// (m). A crane is hired in one of these and erected whole: its jib is
/// never cut down to fit the lot (it slews over the street and lower
/// neighbors, as real ones do). A tight site got a 3 m toy jib before.
pub const CRANE_JIBS: [f32; 3] = [30.0, 40.0, 50.0];
/// [r25-quickfix] How far past the site's edge a tower crane's jib may
/// swing (about the longest jib from a mast by the footprint): the
/// neighbors within it set how high the jib must stand
/// ([`Ctx::crane_clear`]).
pub const CRANE_SWEEP: f32 = 45.0;
/// [r25-quickfix] Highest a tower crane's slewing ring is raised over the
/// building's own top to clear a neighbor (m).
pub const CRANE_CLEAR_OVER: f32 = 30.0;
/// [r25-quickfix] Below this height (m) a job with no room for a tower
/// crane beside it, or one too small to need its reach, gets a mobile
/// crane.
pub const MOBILE_CRANE_BELOW: f32 = 30.0;

/// [r25-quickfix] The standard jib for a job: the shortest model that
/// reaches `need` m (mast to the far side of the work), and longer for the
/// tall jobs (their cranes are the big models), never past the longest.
pub fn crane_jib(need: f32, height: f32) -> f32 {
    let least = if height >= 100.0 { 50.0 } else if height >= 60.0 { 40.0 } else { 30.0 };
    CRANE_JIBS.iter().copied().find(|&j| j >= need.max(least)).unwrap_or(CRANE_JIBS[CRANE_JIBS.len() - 1])
}

/// A tower crane standing clear of the footprint, jib reaching over it
/// ([r25-art] the one crane model, `super::crane`). The mast is drawn into
/// `g`; the head that slews goes to the renderer in `Geometry::cranes`
/// when it animates them ([`Ctx::animated_cranes`]), into `g` otherwise.
/// The mast climbs with the building (14 m over the height built) and is
/// tied to the frame once it is taller than it may stand free.
/// [r25-quickfix] PT31-19: one of the standard models ([`crane_jib`]),
/// its jib whole and its counter-jib in proportion, the jib raised over
/// the tallest neighbor in its sweep. Returns false (and draws nothing)
/// for a low job with no room beside it or too small to need a tower
/// crane's reach: the caller brings a mobile crane instead.
fn tower_crane(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, poly: &[Vec2], built: f32, height: f32) -> bool {
    let paint = crane_paint(c.seed);
    let centre = poly_center(poly);
    // Stand by the footprint on the side with the most room.
    let mut best: Option<(f32, Vec2)> = None;
    for face in c.faces(poly) {
        let p = face.at(0.0, 2.6);
        if !c.inside_local(p) {
            continue;
        }
        let room = distance_to_boundary(p, &c.lot_poly);
        if room > 1.2 && best.map_or(true, |(r, _)| room > r) {
            best = Some((room, p));
        }
    }
    // No room beside it: the crane climbs inside the core.
    let base = best.map(|(_, p)| p).unwrap_or(centre);
    let dir = {
        let d = centre - base;
        if d.length() > 0.5 { d.normalize() } else { Vec2::new(rng.random_range(-1.0..1.0), rng.random_range(-1.0..1.0)).normalize_or(Vec2::X) }
    };
    let far = poly.iter().map(|p| (*p - base).dot(dir)).fold(0.0, f32::max) + 4.0;
    // A low job on a tight lot (no room for the mast beside it) or a small
    // one: a mobile crane does it.
    if height < MOBILE_CRANE_BELOW && (best.is_none() || far < 14.0) {
        return false;
    }
    // A crane drawn standing still (`Ctx::animated_cranes` off: previews
    // and the lot tests, never the game) keeps inside its fence, as all
    // did before; the game's slewing cranes are whole.
    let reach = |d: Vec2, want: f32, least: f32| {
        let side = Vec2::new(-d.y, d.x);
        let mut len = want;
        while len > least && ![-1.0f32, 0.0, 1.0].iter().all(|s| c.inside_local(base + d * len + side * *s)) {
            len -= 0.5;
        }
        len.max(least)
    };
    let jib_len = if c.animated_cranes { crane_jib(far, height) } else { reach(dir, far.min(40.0), 3.0) };
    // The jib clears whatever it may swing over: the building as built
    // and the tallest neighbor in its sweep (a crane is erected above
    // the roofs round it).
    let mast_h = (built + 14.0).min(height + 16.0).max(18.0);
    // A neighbor far above the job (a tower next to a mid-rise) is not
    // cleared: no crane is put up twice the building's height; one there
    // works with its slewing limited, as real ones by a tower do.
    let clear = if c.crane_clear > 0.0 && c.crane_clear + 3.0 <= height + CRANE_CLEAR_OVER { c.crane_clear + 3.0 } else { 0.0 };
    let mast_h = mast_h.max(clear);
    let mut crane = super::crane::TowerCrane::new(c.palette, paint, mast_h, jib_len);
    // [r34-builders] A slewing crane's cab is glazed by the renderer.
    crane.clear_cab = c.animated_cranes;
    // Counter-jib with its counterweights: 0.3 of the jib on every model
    // (9, 12 and 15 m), whole like the jib (it swings over the fence too);
    // a still one inside the fence.
    crane.counter = if c.animated_cranes { jib_len * 0.3 } else { reach(-dir, (jib_len * 0.35).clamp(5.0, 12.0), 2.0) };
    // A tight site: the foundation block as wide as the lot has room for.
    crane.foot = (distance_to_boundary(base, &c.lot_poly) * 2.0).clamp(super::crane::MAST_W + 0.6, super::crane::FOOT);
    if !c.animated_cranes {
        // Drawn standing still, the cab hangs on the side that is over the
        // site, or under the jib's root where neither is.
        let side = Vec2::new(-dir.y, dir.x);
        let over = |s: f32| [0.2f32, 2.2].iter().all(|x| c.inside_local(base + dir * (super::crane::MAST_W * 0.5 + *x) + side * s * (super::crane::CAB_OUT + 0.75)));
        crane.cab_z = if over(1.0) { super::crane::CAB_OUT } else if over(-1.0) { -super::crane::CAB_OUT } else { 0.0 };
    }
    // The trolley, and the hook with a load swinging over the slab: over
    // the footprint, wherever the jib ends (a long jib's tip is out over
    // the street).
    let near = poly.iter().map(|p| (*p - base).dot(dir)).fold(f32::INFINITY, f32::min).max(2.5);
    let over_far = (far - 4.0).max(near + 1.0);
    crane.trolley = ((near + (over_far - near) * rng.random_range(0.15..0.85)) / jib_len).clamp(0.1, 0.9);
    crane.hook_y = (built + 4.0 + rng.random_range(0.0..5.0)).min(crane.jib_y() - 2.5);
    if rng.random_bool(0.7) {
        // A swinging steel bundle is 3.6 m long: only where it clears the fence.
        let at = base + dir * jib_len * crane.trolley;
        let angle = dir.y.atan2(dir.x);
        crane.load = if rng.random_bool(0.5) && poly_inside(c, &rect_yaw(at.x, at.y, 1.9, 0.6, angle + 0.4)) { super::crane::CraneLoad::Bundle(0.4) } else { super::crane::CraneLoad::Skip };
    }
    // Ties to the frame, where the mast stands beside the building: to the
    // nearest point of the footprint (the mast's own axes are the lot's).
    if best.is_some() {
        let n = poly.len();
        let wall = (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                let t = ((base - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
                a + (b - a) * t
            })
            .min_by(|p, q| p.distance_squared(base).total_cmp(&q.distance_squared(base)));
        if let Some(w) = wall.filter(|w| w.distance(base) > 1.4 && w.distance(base) < 9.0) {
            crane.ties = crane.tie_heights(built).into_iter().map(|y| (y, w - base)).collect();
        }
    }
    let mut head = crane.head();
    // Some carry an LED billboard on the counter-jib, by the counterweights:
    // its own random stream, so the rest of the site is drawn as before.
    let mut ad = nd_sim::rng_for(c.seed, 93);
    let back_len = crane.counter;
    if back_len >= 4.0 && ad.random_bool(CRANE_BILLBOARD_CHANCE) {
        let bw = (back_len * 0.8).min(7.0);
        let bh = (bw * 0.42).clamp(1.6, 2.8);
        let mid = -(back_len - 1.2 - bw * 0.5).max(bw * 0.5 + 0.6);
        crane_billboard(&mut head, &mut ad, Vec3::new(mid, crane.jib_y() + 1.2 + bh * 0.5 + 0.35, 0.0), -Vec3::X, bw, bh);
    }
    stand_crane(g, c, &crane, head, base, dir, c.seed);
    true
}

/// [r25-art] Stand a tower crane at lot-local `base` with its jib along
/// `dir`: the mast into `g` (square to the lot), the head to the renderer
/// (`Geometry::cranes`, slewing to the rhythm of `seed`) where it animates
/// cranes, into `g` at that heading otherwise.
pub(super) fn stand_crane(g: &mut Geometry, c: &Ctx, crane: &super::crane::TowerCrane, head: Geometry, base: Vec2, dir: Vec2, seed: u64) {
    let f = &c.frame;
    let pivot = f.to_world(base.x, base.y);
    let at = Vec3::new(pivot.x, 0.0, pivot.y);
    g.append_transformed(&crane.mast(), at, f.yaw());
    let d3 = f.dir3(dir);
    let yaw = d3.z.atan2(d3.x);
    if c.animated_cranes {
        g.cranes.push(CraneRig { pos: pivot, yaw, head, seed, mast_top: crane.mast_top, jib: crane.jib, counter: crane.counter, cab: crane.cab_centre(), glazed: crane.clear_cab });
    } else {
        g.append_transformed(&head, at, yaw);
    }
}

/// Portable site office: a container-like cabin with a lit window and steps.
fn site_cabin(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32) {
    let f = &c.frame;
    let col = pick(rng, &[[0.78, 0.78, 0.76], [0.55, 0.62, 0.68], [0.70, 0.66, 0.58]]);
    container_unit(g, c, rng, p.x, p.y, yaw, CONTAINER_20, CONTAINER_W, CONTAINER_H, 0.25, col);
    // Blocks under it, a lit window on the long side, a door and steps.
    let (s, co) = yaw.sin_cos();
    let at = |lu: f32, lv: f32| Vec2::new(p.x + lu * co - lv * s, p.y + lu * s + lv * co);
    for lu in [-2.6f32, 2.6] {
        let q = at(lu, 0.0);
        f.bx_yaw(g, Concrete, q.x, 0.12, q.y, Vec3::new(0.6, 0.25, 2.4), mul(c.palette.concrete(0), 0.7), yaw);
    }
    let win = at(0.8, -1.27);
    f.bx_yaw(g, Glow, win.x, 1.7, win.y, Vec3::new(1.6, 0.9, 0.03), mul(c.palette.window_warm, 0.9), yaw);
    let door = at(-1.8, -1.27);
    f.bx_yaw(g, Matte, door.x, 1.25, door.y, Vec3::new(0.9, 2.0, 0.04), mul(col, 0.6), yaw);
    let step = at(-1.8, -1.75);
    f.bx_yaw(g, Metal, step.x, 0.12, step.y, Vec3::new(1.0, 0.24, 0.8), mul(c.palette.steel, 0.7), yaw);
    // Aircon and a lamp over the door.
    let ac = at(2.0, 1.3);
    f.bx_yaw(g, Matte, ac.x, 2.0, ac.y, Vec3::new(0.7, 0.5, 0.3), [0.7, 0.7, 0.68], yaw);
    f.bx_yaw(g, Glow, door.x, 2.5, door.y, Vec3::new(0.3, 0.1, 0.1), c.palette.street_lamp, yaw);
}

/// [r14-builders] A builder's van in its colors: a white stripe, a roof
/// rack with a ladder.
pub(super) fn builder_van(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, paint: [f32; 3]) {
    let f = &c.frame;
    vehicle(g, f, c.palette, rng, p, 0.0, yaw, Vehicle::Van, paint);
    let d = Vec2::new(yaw.cos(), yaw.sin());
    // Roof rack and ladder.
    f.bx_yaw(g, Metal, p.x, 2.42, p.y, Vec3::new(3.0, 0.06, 1.5), mul(c.palette.steel, 0.8), yaw);
    let l = p - d * 0.1;
    f.bx_yaw(g, Metal, l.x, 2.52, l.y, Vec3::new(3.2, 0.08, 0.45), [0.75, 0.75, 0.7], yaw);
}

/// [r14-builders] A builder's own flatbed truck in its colors, with a
/// headboard, pallets of blocks and bricks and a steel bundle on the deck.
pub(super) fn builder_lorry(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, paint: [f32; 3]) {
    let f = &c.frame;
    let pal = c.palette;
    let d = Vec2::new(yaw.cos(), yaw.sin());
    let n = Vec2::new(-d.y, d.x);
    for (a, s) in [(2.4f32, 1.0f32), (2.4, -1.0), (-1.4, 1.0), (-1.4, -1.0), (-2.6, 1.0), (-2.6, -1.0)] {
        let q = p + d * a + n * s;
        f.bx_yaw(g, Matte, q.x, 0.45, q.y, Vec3::new(0.9, 0.9, 0.32), DARK, yaw);
    }
    f.bx_yaw(g, Matte, p.x, 0.95, p.y, Vec3::new(7.0, 0.3, 1.7), CHARCOAL, yaw);
    let cab = p + d * 2.65;
    f.bx_yaw(g, Metal, cab.x, 1.95, cab.y, Vec3::new(1.7, 1.9, 2.25), paint, yaw);
    let ws = p + d * 3.52;
    f.bx_yaw(g, Glass, ws.x, 2.3, ws.y, Vec3::new(0.04, 0.8, 1.9), [0.1, 0.13, 0.16], yaw);
    // A white stripe along the cab.
    f.bx_yaw(g, Matte, cab.x, 1.45, cab.y, Vec3::new(1.72, 0.14, 2.27), [0.92, 0.92, 0.9], yaw);
    let bed = p - d * 0.95;
    f.bx_yaw(g, Metal, bed.x, 1.18, bed.y, Vec3::new(4.7, 0.16, 2.3), mul(pal.steel, 0.6), yaw);
    let hb = p + d * 1.6;
    f.bx_yaw(g, Metal, hb.x, 1.8, hb.y, Vec3::new(0.12, 1.1, 2.2), mul(paint, 0.85), yaw);
    // The load.
    for (k, a) in [-2.6f32, -1.3].into_iter().enumerate() {
        let q = p + d * a;
        f.bx_yaw(g, Wood, q.x, 1.33, q.y, Vec3::new(1.15, 0.14, 1.0), pal.wood, yaw);
        let (s, col) = if k == 0 { (Brick, mul(pick(rng, &pal.brick), 0.95)) } else { (Concrete, mul(pick(rng, &pal.concrete), 0.95)) };
        f.bx_yaw(g, s, q.x, 1.76, q.y, Vec3::new(1.05, 0.72, 0.9), col, yaw);
    }
    let q = p + d * 0.1 + n * 0.3;
    f.bx_yaw(g, Metal, q.x, 1.42, q.y, Vec3::new(1.6, 0.3, 0.7), mul(pal.steel, 0.9), yaw);
}

/// A truck with a mixer drum on the back.
fn mixer_truck(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32) {
    let f = &c.frame;
    let col = pick(rng, &[[0.85, 0.85, 0.82], [0.75, 0.25, 0.1], [0.2, 0.3, 0.45]]);
    vehicle(g, f, c.palette, rng, p, 0.0, yaw, Vehicle::Truck, col);
    // Drum: a tilted tube over the body, hopper at the back.
    let w = f.to_world(p.x, p.y);
    let a = f.yaw() + yaw;
    let (sn, cs) = a.sin_cos();
    let at = |dx: f32, y: f32, dz: f32| Vec3::new(w.x + dx * cs - dz * sn, y, w.y + dx * sn + dz * cs);
    let drum = pick(rng, &[[0.9, 0.55, 0.1], [0.8, 0.8, 0.78], [0.3, 0.55, 0.3]]);
    g.part(Metal).tube(at(-3.6, 3.9, 0.0), at(0.6, 3.0, 0.0), 1.1, 10, rgba(drum));
    g.part(Metal).tube(at(-3.6, 3.9, 0.0), at(-4.4, 4.1, 0.0), 0.6, 8, rgba(mul(drum, 0.8)));
    g.part(Matte).boxed(at(-4.6, 4.3, 0.0), Vec3::new(0.8, 0.9, 1.0), a, rgba(DARK));
    g.part(Matte).boxed(at(-4.4, 2.3, 0.0), Vec3::new(0.3, 1.6, 0.3), a, rgba(mul(c.palette.steel, 0.6)));
    // Wet concrete splashed down the chute.
    g.part(Concrete).boxed(at(-4.9, 0.3, 0.6), Vec3::new(1.2, 0.08, 1.0), a + 0.3, rgba(mul(c.palette.concrete(0), 0.6)));
}

/// Pallet of blocks, bundle of steel, stack of pipe or drums.
pub(super) fn material_stack(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32) {
    let f = &c.frame;
    let pal = c.palette;
    match rng.random_range(0..5) {
        0 | 1 => {
            // Pallet of blocks under a tarp sometimes.
            f.bx_yaw(g, Wood, p.x, 0.08, p.y, Vec3::new(1.2, 0.14, 1.0), pal.wood, yaw);
            let layers = rng.random_range(2..5);
            for k in 0..layers {
                f.bx_yaw(g, Concrete, p.x, 0.15 + 0.25 + k as f32 * 0.5, p.y, Vec3::new(1.1, 0.5, 0.9), mul(pick(rng, &pal.concrete), 0.95), yaw);
            }
            if rng.random_bool(0.4) {
                f.bx_yaw(g, Tarp, p.x, 0.15 + layers as f32 * 0.5 + 0.03, p.y, Vec3::new(1.25, 0.06, 1.05), pick(rng, &pal.tarp_colors), yaw);
            }
        }
        2 => {
            // Steel bundle on bearers.
            for lv in [-0.4f32, 0.4] {
                let (s, co) = yaw.sin_cos();
                let q = Vec2::new(p.x - lv * s, p.y + lv * co);
                f.bx_yaw(g, Wood, q.x, 0.1, q.y, Vec3::new(0.15, 0.2, 1.2), pal.wood, yaw);
            }
            f.bx_yaw(g, Metal, p.x, 0.35, p.y, Vec3::new(6.0, 0.3, 0.9), mul(pal.steel, 0.9), yaw);
            f.bx_yaw(g, Metal, p.x, 0.62, p.y, Vec3::new(6.0, 0.24, 0.6), mul(pal.steel, 0.8), yaw);
        }
        3 => {
            // Rebar: long rusty rods.
            f.bx_yaw(g, Rust, p.x, 0.15, p.y, Vec3::new(5.0, 0.3, 0.7), c.palette.rust, yaw);
            f.bx_yaw(g, Rust, p.x, 0.38, p.y, Vec3::new(5.0, 0.18, 0.45), mul(c.palette.rust, 1.1), yaw);
        }
        _ => {
            // Drums and a gas bottle cage.
            for k in 0..rng.random_range(2..5) {
                let q = p + Vec2::new((k % 2) as f32 * 0.7, (k / 2) as f32 * 0.7);
                let w = f.to_world(q.x, q.y);
                g.part(Metal).cylinder(w, 0.3, 0.3, 0.0, 0.9, 10, rgba(pick(rng, &[[0.2, 0.3, 0.6], [0.7, 0.1, 0.1], c.palette.rust, [0.8, 0.8, 0.75]])));
            }
            f.bx_yaw(g, Matte, p.x + 1.4, 0.7, p.y, Vec3::new(1.0, 1.4, 0.8), mul(pal.steel, 0.6), yaw);
        }
    }
}

/// [r14-materials] A stack of one material from the site's stockpile:
/// brick pallets, cement bags, a sand heap, steel and rebar on bearers,
/// timber packs, glass on an A-frame, pipe, roofing and insulation pallets,
/// crates of fittings, a scrap heap.
fn material_pile(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, good: nd_sim::market::Resource) {
    use nd_sim::market::Resource as R;
    let f = &c.frame;
    let pal = c.palette;
    let pallet = |g: &mut Geometry, q: Vec2, col: [f32; 3], layers: i32, tarp: bool| {
        f.bx_yaw(g, Wood, q.x, 0.08, q.y, Vec3::new(1.2, 0.14, 1.0), pal.wood, yaw);
        f.bx_yaw(g, Matte, q.x, 0.15 + layers as f32 * 0.25, q.y, Vec3::new(1.1, layers as f32 * 0.5, 0.95), col, yaw);
        if tarp {
            f.bx_yaw(g, Tarp, q.x, 0.15 + layers as f32 * 0.5 + 0.03, q.y, Vec3::new(1.2, 0.06, 1.0), pal.tarp_colors[0], yaw);
        }
    };
    let (s, co) = yaw.sin_cos();
    let along = |d: f32| Vec2::new(p.x + d * co, p.y + d * s);
    match good {
        R::Bricks => {
            for k in 0..rng.random_range(2..4) {
                pallet(g, along(k as f32 * 1.35), [0.56, 0.25, 0.17], 2, false);
            }
        }
        R::Cement | R::Concrete => {
            for k in 0..2 {
                pallet(g, along(k as f32 * 1.35), [0.78, 0.76, 0.72], rng.random_range(1..3), rng.random_bool(0.5));
            }
        }
        R::Aggregate => {
            let r = rng.random_range(1.4..2.4);
            spoil_heap(g, c, rng, p, r);
        }
        R::Steel => {
            for lv in [-0.4f32, 0.4] {
                let q = Vec2::new(p.x - lv * s, p.y + lv * co);
                f.bx_yaw(g, Wood, q.x, 0.1, q.y, Vec3::new(0.15, 0.2, 1.2), pal.wood, yaw);
            }
            f.bx_yaw(g, Metal, p.x, 0.35, p.y, Vec3::new(6.0, 0.3, 0.9), mul(pal.steel, 0.9), yaw);
            f.bx_yaw(g, Metal, p.x, 0.62, p.y, Vec3::new(6.0, 0.24, 0.6), mul(pal.steel, 0.8), yaw);
        }
        R::Rebar | R::Metal => {
            f.bx_yaw(g, Rust, p.x, 0.15, p.y, Vec3::new(5.0, 0.3, 0.7), pal.rust, yaw);
            f.bx_yaw(g, Rust, p.x, 0.38, p.y, Vec3::new(5.0, 0.18, 0.45), mul(pal.rust, 1.1), yaw);
        }
        R::Timber => {
            for k in 0..2 {
                let q = along(k as f32 * 1.4 - 0.7);
                f.bx_yaw(g, Wood, q.x, 0.08, q.y, Vec3::new(0.2, 0.16, 1.2), mul(pal.wood, 0.8), yaw);
            }
            f.bx_yaw(g, Wood, p.x, 0.5, p.y, Vec3::new(4.2, 0.7, 1.1), mix(pal.wood, [0.78, 0.62, 0.42], 0.6), yaw);
            f.bx_yaw(g, Matte, p.x, 0.5, p.y, Vec3::new(0.06, 0.74, 1.14), [0.9, 0.55, 0.1], yaw);
        }
        R::Glass => {
            f.bx_yaw(g, Matte, p.x, 0.9, p.y, Vec3::new(2.4, 1.8, 0.12), mul(pal.steel, 0.6), yaw);
            for side in [-1.0f32, 1.0] {
                let q = Vec2::new(p.x - side * 0.2 * s, p.y + side * 0.2 * co);
                f.bx_yaw(g, Matte, q.x, 0.9, q.y, Vec3::new(2.2, 1.7, 0.06), [0.45, 0.62, 0.68], yaw);
            }
        }
        R::Pipe => {
            for k in 0..3 {
                let q = Vec2::new(p.x - (k as f32 - 1.0) * 0.32 * s, p.y + (k as f32 - 1.0) * 0.32 * co);
                f.bx_yaw(g, Matte, q.x, 0.16, q.y, Vec3::new(4.0, 0.3, 0.3), [0.82, 0.82, 0.8], yaw);
            }
            f.bx_yaw(g, Matte, p.x, 0.46, p.y, Vec3::new(4.0, 0.3, 0.3), [0.25, 0.25, 0.27], yaw);
        }
        R::Roofing => pallet(g, p, [0.24, 0.24, 0.26], 2, false),
        R::Insulation => {
            for k in 0..2 {
                pallet(g, along(k as f32 * 1.35), [0.92, 0.78, 0.3], 3, false);
            }
        }
        R::Paint => pallet(g, p, [0.85, 0.85, 0.82], 1, false),
        _ => pallet(g, p, mix(pal.wood, [0.6, 0.5, 0.35], 0.5), 2, rng.random_bool(0.4)),
    }
}

/// Heap of spoil or sand.
fn spoil_heap(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32) {
    let f = &c.frame;
    let rot = rng.random_range(0.0..1.0);
    let bottom = fit_inside(c, &ngon(p.x, p.y, r, 8, rot));
    let top = ngon(poly_center(&bottom).x, poly_center(&bottom).y, r * 0.25, 8, rot);
    let col = if rng.random_bool(0.5) { c.palette.dirt } else { mix(c.palette.gravel, [0.6, 0.5, 0.35], 0.5) };
    loft(g, f, Dirt, &bottom, &top, 0.0, r * 0.55, mul(col, 0.9));
}

/// [fix/buildings-ui] Paint of the X on a condemned roof.
const CONDEMNED_X: [f32; 3] = [0.85, 0.08, 0.06];

/// The top of a building's mass as drawn (walls, glass and roofs; not
/// masts, signs or lights).
pub fn mass_top(g: &Geometry) -> f32 {
    [Concrete, Plaster, Brick, Stone, Panel, Glass, WornConcrete, WornPlaster, WornBrick, WornPanel]
        .iter()
        .filter_map(|s| g.parts.get(s.index()))
        .flat_map(|m| m.positions.iter().map(|p| p[1]))
        .fold(0.0, f32::max)
}

/// The main roof of a building as drawn: the highest level of flat mass
/// surface that covers a fair share of the whole roofed area (a parapet's
/// cap or a plant room does not), and the world (x, z) corners on it.
pub fn roof_plane(g: &Geometry) -> Option<(f32, Vec<Vec2>)> {
    use std::collections::BTreeMap;
    const BUCKET: f32 = 0.25;
    let mut levels: BTreeMap<i32, (f32, Vec<Vec2>)> = BTreeMap::new();
    for s in [Concrete, Plaster, Brick, Stone, Panel, Glass, Metal, WornConcrete, WornPlaster, WornBrick, WornPanel, WornMetal] {
        let Some(m) = g.parts.get(s.index()) else { continue };
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            let n = (b - a).cross(c - a);
            let area = n.length() * 0.5;
            if area < 1e-3 || n.normalize().y.abs() < 0.95 || (a.y - b.y).abs() > 0.05 || (a.y - c.y).abs() > 0.05 {
                continue;
            }
            let e = levels.entry((a.y / BUCKET).round() as i32).or_default();
            e.0 += area;
            e.1.extend([a, b, c].map(|p| Vec2::new(p.x, p.z)));
        }
    }
    let total: f32 = levels.values().map(|l| l.0).sum::<f32>();
    let biggest = levels.values().map(|l| l.0).fold(0.0, f32::max);
    if total <= 0.0 {
        return None;
    }
    let (k, (_, pts)) = levels.into_iter().rev().find(|(k, l)| *k > 4 && l.0 >= biggest * 0.3)?;
    Some((k as f32 * BUCKET, pts))
}

/// Red X's painted over a roof outline (lot-local) at height `y`: one per
/// square of about 14 m that fits, or one smaller over the middle.
fn roof_crosses(g: &mut Geometry, c: &Ctx, outline: &[Vec2], y: f32) {
    if outline.len() < 3 {
        return;
    }
    let f = &c.frame;
    // Inside the roof's outline (a hull) and the footprint itself, which
    // an L-shaped building's hull overreaches.
    let on_roof = |q: Vec2| point_in_polygon(q, outline) && (c.poly.len() < 3 || point_in_polygon(q, &c.poly)) && c.inside_local(q);
    let fits = |p: Vec2, r: f32| on_roof(p) && (0..4).all(|k| {
        let a = std::f32::consts::FRAC_PI_4 + k as f32 * std::f32::consts::FRAC_PI_2;
        on_roof(p + Vec2::new(a.cos(), a.sin()) * r * 1.45)
    });
    let mut x = |p: Vec2, r: f32| {
        for a in [std::f32::consts::FRAC_PI_4, -std::f32::consts::FRAC_PI_4] {
            f.bx_yaw(g, Matte, p.x, y + 0.06, p.y, Vec3::new(r * 2.6, 0.06, (r * 0.22).clamp(0.5, 1.4)), CONDEMNED_X, a);
        }
    };
    let (lo, hi) = bounds(outline);
    let cell = 14.0;
    let r = cell * 0.32;
    let (nx, ny) = (((hi.x - lo.x) / cell).floor() as i32, ((hi.y - lo.y) / cell).floor() as i32);
    let mut drawn = 0;
    if nx >= 2 || ny >= 2 {
        let start = lo + Vec2::new(((hi.x - lo.x) - nx.max(1) as f32 * cell) * 0.5, ((hi.y - lo.y) - ny.max(1) as f32 * cell) * 0.5);
        for i in 0..nx.max(1) {
            for j in 0..ny.max(1) {
                let p = start + Vec2::new((i as f32 + 0.5) * cell, (j as f32 + 0.5) * cell);
                if drawn < 12 && fits(p, r) {
                    x(p, r);
                    drawn += 1;
                }
            }
        }
    }
    if drawn == 0 {
        let p = poly_center(outline);
        let mut r = (inradius(outline) * 0.62).min(6.0);
        while r >= 1.2 && !fits(p, r) {
            r *= 0.8;
        }
        if r >= 1.2 {
            x(p, r);
        }
    }
}

/// [fix/buildings-ui] A building with its power off for good (stripped out
/// for demolition): its window lights go, leaving the dark glass behind
/// them, and its signs, neon and lamps are dead fittings, drawn matte.
pub fn lights_out(g: &mut Geometry) {
    let glow = std::mem::take(g.part(Glow));
    let mut dead = crate::mesh::MeshData::default();
    for t in glow.indices.chunks_exact(3) {
        if t.iter().all(|&i| glow.colors[i as usize][3] >= WINDOW_LIGHT_MARK) {
            continue;
        }
        for &i in t {
            let i = i as usize;
            let [r, gr, b, _] = glow.colors[i];
            let dim = |v: f32| (v * 0.25).min(0.35);
            dead.positions.push(glow.positions[i]);
            dead.normals.push(glow.normals[i]);
            dead.colors.push([dim(r), dim(gr), dim(b), 1.0]);
            dead.uvs.push(glow.uvs[i]);
            dead.tangents.push(glow.tangents[i]);
            dead.indices.push(dead.positions.len() as u32 - 1);
        }
    }
    g.part(Matte).append(&dead);
}

// ── demolition ──────────────────────────────────────────────────────────

/// Share of the job spent on the structure itself; the rest is the last of
/// the rubble and the slab being broken out.
const WRECK_END: f32 = 0.8;
/// Share spent putting the hoarding up and stripping out before the
/// machines start on the structure.
const STRIP_OUT: f32 = 0.08;
/// Above this the excavator cannot reach the cut: a small machine works on
/// the top slab and a tower crane lowers it down.
const HIGH_REACH: f32 = 26.0;

/// A demolition site at `progress` in `0..1`. `g` holds the building as it
/// stood: it is cut down from the top as the work goes on (triangles above
/// the working level are dropped, those across it are clipped), and the
/// site is drawn around what is left: hoarding with a gate, the broken top
/// slab with rebar, a high-reach excavator (or a small one on the roof and
/// a tower crane for tall jobs), rubble heaps, a dump truck being loaded
/// and the crew. After the structure is down the heaps are cleared until
/// bare earth is left.
/// A site's perimeter: plywood hoarding around the lot with a gate on the
/// street side, a sign board on it and floodlights on two corners. The
/// street face, for what stands by the gate.
fn site_perimeter(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) -> Face {
    let hoard = {
        let h = offset_poly(&c.lot_poly, 0.3);
        if h.len() >= 3 { h } else { c.lot_poly.clone() }
    };
    let faces = c.faces(&hoard);
    let front_i = faces
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| (a.out.dot(Vec2::new(0.0, -1.0)) * a.len).total_cmp(&(b.out.dot(Vec2::new(0.0, -1.0)) * b.len)))
        .map(|(i, _)| i)
        .unwrap_or(0);
    for (i, face) in faces.iter().enumerate() {
        hoarding(g, c, rng, face, if i == front_i { Some((face.len * 0.5).min(6.0)) } else { None });
    }
    let front = faces[front_i];
    if front.len > 8.0 {
        sign_board(g, c, rng, &front, -front.len * 0.3, HOARDING_H * 0.55, (front.len * 0.25).min(4.0), 1.1);
    }
    // Floodlights on two corners.
    for k in [0usize, hoard.len() / 2] {
        let corner = hoard[k % hoard.len()];
        let p = corner.lerp(poly_center(&hoard), 0.08);
        if c.inside_local(p) {
            floodlight(g, c, p, 6.5);
        }
    }
    front
}

pub fn demolition_site(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, progress: f32) {
    let f = &c.frame;
    let pal = c.palette;
    let s = progress.clamp(0.0, 1.0);
    let top = g.parts.iter().flat_map(|m| m.positions.iter().map(|p| p[1])).fold(0.0f32, f32::max);
    let wreck = ((s - STRIP_OUT) / (WRECK_END - STRIP_OUT)).clamp(0.0, 1.0);
    let cut = top * (1.0 - wreck);
    let cut_points = if wreck > 0.0 { clip_above(g, cut) } else { Vec::new() };
    let concrete = mul(pick(rng, &pal.concrete), 0.8);
    let poly = &c.poly;

    if s >= WRECK_END {
        // The structure is down: broken ground where it stood.
        ground(g, f, Dirt, &c.lot_poly, 0.02, pal.dirt);
    }

    let front = site_perimeter(g, c, rng);

    // The broken top: a raw slab over what the cut left, rubble on it and
    // rebar sticking up round its edge.
    let hull: Vec<Vec2> = convex_hull(&cut_points.iter().map(|p| f.to_local(*p)).collect::<Vec<_>>());
    // A sliver of a hull (a cut through one thin wall) offsets into a
    // bow-tie whose cap folds over: no slab on it.
    let hull = if hull.len() >= 3 && polygon_area(&hull).abs() > 6.0 && inradius(&hull) > 0.8 && poly_inside(c, &hull) { hull } else { Vec::new() };
    broken_top(g, c, &hull, cut, concrete);

    // [fix/buildings-ui] Condemned: a big X on the roof (on the broken top
    // once the machines are at it), read from the air.
    if s < WRECK_END {
        let roof = if wreck > 0.0 { (!hull.is_empty()).then(|| (cut, hull.clone())) } else { roof_plane(g).map(|(y, pts)| (y, convex_hull(&pts.iter().map(|p| f.to_local(*p)).collect::<Vec<_>>()))) };
        if let Some((y, outline)) = roof {
            roof_crosses(g, c, &outline, y);
        }
    }

    // Site clutter stays inside the fence and, while the structure stands,
    // off its footprint and its scaffold.
    let standing = s < WRECK_END;
    let keep_out = if standing { offset_poly(poly, -1.6) } else { Vec::new() };
    let clear = |p: Vec2| c.inside_local(p) && distance_to_boundary(p, &c.lot_poly) > 1.4 && !(keep_out.len() >= 3 && point_in_polygon(p, &keep_out));

    // The machine.
    let working = demolition_machine(g, c, s, &hull, cut, top, standing, &clear);

    // [fix/buildings-ui] The siding: scaffold sheeted in debris netting
    // round what stands, going up while the building is stripped out and
    // coming down with the cut, open on the side the machine bites.
    if standing && poly.len() >= 3 {
        let mass = mass_top(g);
        let h = if wreck > 0.0 { cut } else { mass * (s / STRIP_OUT).clamp(0.0, 1.0) };
        if h > 2.0 {
            siding(g, c, poly, h.min(mass + 1.0), mul(c.palette.steel, 0.9), working);
        }
    }

    // Rubble heaps: growing while the structure comes down, carted away after.
    let heaps = if standing { (1.0 + wreck * 5.0).round() as i32 } else { (6.0 * (1.0 - (s - WRECK_END) / (1.0 - WRECK_END))).round() as i32 };
    for k in 0..heaps.max(0) {
        let rng = &mut sub(c, 400 + k as u64);
        let at = if standing { c.random_inside(rng, 2.0) } else { random_in_poly(rng, poly, 1.0).or_else(|| c.random_inside(rng, 2.0)) };
        let Some(p) = at else { continue };
        if !clear(p) {
            continue;
        }
        let r = rng.random_range(1.4..2.8) * (0.6 + 0.4 * wreck);
        rubble_heap(g, c, rng, p, r, concrete);
    }

    // A dump truck by the gate being loaded.
    let truck_at = front.at(front.len * 0.22, -5.2);
    let rng = &mut sub(c, 22);
    let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
    let truck_yaw = front.yaw() + std::f32::consts::FRAC_PI_2 * side;
    let (axis, across) = (Vec2::new(truck_yaw.cos(), truck_yaw.sin()), front.tangent);
    let truck_room = [axis * 4.3, axis * -4.3, across * 1.4, across * -1.4, axis * 4.3 + across * 1.3, axis * -4.3 - across * 1.3].iter().all(|o| clear(truck_at + *o));
    if s > STRIP_OUT && s < 0.97 && clear(truck_at) && truck_room {
        dump_truck(g, c, rng, truck_at, truck_yaw, concrete);
    }
    let cabin_at = front.at(-front.len * 0.32, -3.6);
    let cabin_room = [front.tangent * 3.3, front.tangent * -3.3, front.out * 1.4, front.out * -1.6].iter().all(|o| clear(cabin_at + *o));
    if clear(cabin_at) && cabin_room {
        site_cabin(g, c, &mut sub(c, 4), cabin_at, front.yaw());
    }

    // [r45-people] The wreckers' crew: a firm from out of town's, whom the sim
    // does not know by name.
    if (0.03..=0.97).contains(&s) {
        let n = 2 + (c.floors as usize / 8).min(3);
        for k in 0..n as u64 {
            let rng = &mut sub(c, 300 + k);
            if let Some(p) = (0..4).find_map(|_| foothold(g, f, c.random_inside(rng, 1.5)?, YARD)) {
                let (seed, yaw) = (rng.random::<u64>(), rng.random_range(0.0..std::f32::consts::TAU));
                g.people.push(StandIn::new(seed, 21 + (seed % 40) as u8, nd_sim::Tier::Low, p, yaw).as_(Duty::Site, Stance::Up));
            }
        }
    }
}

/// The raw slab over what a demolition's cut left, rebar round its edge
/// and rubble on it.
fn broken_top(g: &mut Geometry, c: &Ctx, hull: &[Vec2], cut: f32, concrete: [f32; 3]) {
    let (f, pal) = (&c.frame, c.palette);
    if cut > 0.6 && !hull.is_empty() {
        extrude(g, f, Concrete, &offset_poly(hull, 0.1), (cut - 0.3).max(0.0), cut, mul(concrete, 0.75));
        let rng = &mut sub(c, 20);
        for face in c.faces(hull) {
            if face.len < 1.5 {
                continue;
            }
            let n = (face.len / 1.2) as i32;
            for k in 0..n {
                let t = -face.len * 0.5 + (k as f32 + 0.5) * (face.len / n.max(1) as f32);
                let h = rng.random_range(0.4..1.3);
                face.bx(g, f, Rust, t, cut + h * 0.5, -0.3, Vec3::new(0.05, h, 0.05), pal.rust);
            }
        }
        for _ in 0..rng.random_range(2..5) {
            if let Some(p) = random_in_poly(rng, hull, 1.0) {
                let r = rng.random_range(0.6..1.4);
                let bottom = ngon(p.x, p.y, r, 7, rng.random_range(0.0..1.0));
                if polygon_inside(&bottom, hull) {
                    loft(g, f, Concrete, &bottom, &ngon(p.x, p.y, r * 0.3, 7, 0.3), cut, cut + r * 0.5, mul(concrete, 0.9));
                }
            }
        }
    }
}

/// The demolition's machine at stage `s`: on the roof of a tall job under
/// a tower crane, a high-reach excavator beside a standing one, or loading
/// out the last heaps.
#[allow(clippy::too_many_arguments)]
fn demolition_machine(g: &mut Geometry, c: &Ctx, s: f32, hull: &[Vec2], cut: f32, top: f32, standing: bool, clear: &impl Fn(Vec2) -> bool) -> Option<usize> {
    let poly = &c.poly;
    let mut working = None;
    if s > STRIP_OUT * 0.5 && s < 0.98 {
        let rng = &mut sub(c, 21);
        // A small excavator on the top slab, turned so it and its arm
        // stay on the slab.
        let on_roof = |g: &mut Geometry, rng: &mut _| -> bool {
            if hull.is_empty() || cut < 3.0 {
                return false;
            }
            let p = poly_center(hull);
            let inner = offset_poly(hull, 1.0);
            if inner.len() < 3 {
                return false;
            }
            let yaw0 = rng_angle(rng);
            let on_slab = |yaw: f32| {
                let (d, n) = (Vec2::new(yaw.cos(), yaw.sin()), Vec2::new(-yaw.sin(), yaw.cos()));
                [d * 5.6, d * -2.6, n * 1.8, n * -1.8, d * 2.6 + n * 1.8, d * 2.6 - n * 1.8, d * -2.6 + n * 1.8, d * -2.6 - n * 1.8].iter().all(|o| point_in_polygon(p + *o, &inner))
            };
            match (0..8).map(|k| yaw0 + k as f32 * std::f32::consts::FRAC_PI_4).find(|&y| on_slab(y)) {
                Some(yaw) => {
                    excavator(g, c, rng, p, cut, yaw, None);
                    true
                }
                None => false,
            }
        };
        if cut > HIGH_REACH && !hull.is_empty() {
            // Tall job: the machine works on the roof, a tower crane lowers
            // the pieces.
            on_roof(g, rng);
            let _ = tower_crane(g, c, &mut sub(c, 3), poly, cut, top);
        } else if standing {
            // A high-reach excavator on the ground facing the building, its
            // arm at the cut; on a lot with no room beside the building, a
            // small machine on the roof instead.
            let target_y = (cut + 0.6).max(1.6);
            let mut spot: Option<(Vec2, Vec2, f32)> = None;
            'faces: for (fi, face) in c.faces(poly).into_iter().enumerate() {
                let yaw = (-face.out).y.atan2(-face.out.x);
                for d in [5.5f32, 4.5, 3.6] {
                    let p = face.at(0.0, d);
                    if fits(c, p, yaw, clear) {
                        spot = Some((p, face.mid(), yaw));
                        working = Some(fi);
                        break 'faces;
                    }
                }
            }
            match spot {
                Some((p, target, yaw)) => excavator(g, c, rng, p, 0.0, yaw, Some((target, target_y))),
                None => {
                    on_roof(g, rng);
                }
            }
        } else if let Some(p) = random_in_poly(rng, poly, 3.0) {
            // Loading out the last heaps from where the building was.
            let yaw = rng_angle(rng);
            let tip = p + Vec2::new(yaw.cos(), yaw.sin()) * 5.6;
            if fits(c, p, yaw, clear) && clear(tip) && distance_to_boundary(tip, &c.lot_poly) > 0.6 {
                excavator(g, c, rng, p, 0.0, yaw, None);
            }
        }
    }
    working
}

/// Drop everything above `cut` from the geometry; triangles crossing it are
/// clipped at it. Returns the world (x, z) points where walls were cut.
pub fn clip_above(g: &mut Geometry, cut: f32) -> Vec<Vec2> {
    // (A tree is felled, not cut off at that height.)
    g.trees.retain(|t| t.at.y + t.height() <= cut);
    let mut points = Vec::new();
    for m in g.parts.iter_mut() {
        if m.is_empty() {
            continue;
        }
        let old = std::mem::take(m);
        let mut remap: Vec<u32> = vec![u32::MAX; old.positions.len()];
        let mut keep = |m: &mut crate::mesh::MeshData, i: u32| -> u32 {
            let k = i as usize;
            if remap[k] == u32::MAX {
                remap[k] = m.positions.len() as u32;
                m.positions.push(old.positions[k]);
                m.normals.push(old.normals[k]);
                m.colors.push(old.colors[k]);
                m.uvs.push(old.uvs[k]);
                m.tangents.push(old.tangents[k]);
            }
            remap[k]
        };
        for tri in old.indices.chunks_exact(3) {
            let ys = [old.positions[tri[0] as usize][1], old.positions[tri[1] as usize][1], old.positions[tri[2] as usize][1]];
            if ys.iter().all(|&y| y <= cut) {
                for &i in tri {
                    let n = keep(m, i);
                    m.indices.push(n);
                }
                continue;
            }
            if ys.iter().all(|&y| y > cut) {
                continue;
            }
            // Sutherland–Hodgman against the plane y = cut, keeping below.
            let mut out: Vec<u32> = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let (ya, yb) = (ys[k], ys[(k + 1) % 3]);
                if ya <= cut {
                    out.push(keep(m, a));
                }
                if (ya <= cut) != (yb <= cut) {
                    let t = (cut - ya) / (yb - ya);
                    let (ia, ib) = (a as usize, b as usize);
                    let lerp3 = |p: [f32; 3], q: [f32; 3]| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
                    let lerp4 = |p: [f32; 4], q: [f32; 4]| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t, p[3] + (q[3] - p[3]) * t];
                    let pos = lerp3(old.positions[ia], old.positions[ib]);
                    points.push(Vec2::new(pos[0], pos[2]));
                    m.positions.push(pos);
                    m.normals.push(Vec3::from(lerp3(old.normals[ia], old.normals[ib])).normalize_or(Vec3::from(old.normals[ia])).to_array());
                    m.colors.push(lerp4(old.colors[ia], old.colors[ib]));
                    let (ua, ub) = (old.uvs[ia], old.uvs[ib]);
                    m.uvs.push([ua[0] + (ub[0] - ua[0]) * t, ua[1] + (ub[1] - ua[1]) * t]);
                    m.tangents.push(lerp4(old.tangents[ia], old.tangents[ib]));
                    out.push(m.positions.len() as u32 - 1);
                }
            }
            // A triangle grazing the cut leaves a sliver whose winding is
            // rounding noise: dropped.
            for k in 1..out.len().saturating_sub(1) {
                let [a, b, c] = [out[0], out[k], out[k + 1]].map(|i| Vec3::from(m.positions[i as usize]));
                if (b - a).cross(c - a).length() > 1e-5 {
                    m.indices.extend_from_slice(&[out[0], out[k], out[k + 1]]);
                }
            }
        }
    }
    points
}

/// Convex hull, counter-clockwise (Andrew's monotone chain).
fn convex_hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.distance_squared(*b) < 1e-4);
    if p.len() < 3 {
        return p;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut hull: Vec<Vec2> = Vec::with_capacity(p.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &Vec2>> = if pass == 0 { Box::new(p.iter()) } else { Box::new(p.iter().rev()) };
        for &q in iter {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0 {
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
    }
    hull
}

fn polygon_inside(inner: &[Vec2], outer: &[Vec2]) -> bool {
    inner.iter().all(|p| point_in_polygon(*p, outer))
}

fn rng_angle(rng: &mut impl Rng) -> f32 {
    rng.random_range(0.0..std::f32::consts::TAU)
}

/// Room for an excavator's body (tracks 4.6 × 3.0 m, turning) at `p`.
fn fits(c: &Ctx, p: Vec2, yaw: f32, clear: &impl Fn(Vec2) -> bool) -> bool {
    let d = Vec2::new(yaw.cos(), yaw.sin());
    let n = Vec2::new(-d.y, d.x);
    // Corners, sides and the bucket's reach, all clear of the fence.
    let pts = [d * 2.6 + n * 1.8, d * 2.6 - n * 1.8, -d * 2.6 + n * 1.8, -d * 2.6 - n * 1.8, n * 1.8, -n * 1.8, -d * 2.6, d * 2.6];
    clear(p) && pts.iter().all(|o| c.inside_local(p + *o) && distance_to_boundary(p + *o, &c.lot_poly) > 0.4)
}

/// A tracked excavator at `p`, standing at height `y`, facing `yaw`
/// (lot-local). With `reach`, a long demolition arm runs from the cab to
/// that point and height, ending in a crusher; without, a short digging arm.
fn excavator(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, y: f32, yaw: f32, reach: Option<(Vec2, f32)>) {
    let f = &c.frame;
    let body = c.palette.crane;
    let dark = mul(c.palette.steel, 0.4);
    let d = Vec2::new(yaw.cos(), yaw.sin());
    let n = Vec2::new(-d.y, d.x);
    // Tracks, turntable, house with counterweight, cab.
    for side in [-1.0f32, 1.0] {
        let q = p + n * side * 1.15;
        f.bx_yaw(g, Matte, q.x, y + 0.45, q.y, Vec3::new(4.4, 0.9, 0.7), dark, yaw);
    }
    f.bx_yaw(g, Metal, p.x, y + 1.0, p.y, Vec3::new(1.6, 0.25, 1.6), dark, yaw);
    f.bx_yaw(g, Matte, p.x, y + 1.7, p.y, Vec3::new(3.0, 1.2, 2.5), body, yaw);
    let back = p - d * 1.6;
    f.bx_yaw(g, Matte, back.x, y + 1.6, back.y, Vec3::new(0.6, 1.0, 2.4), mul(body, 0.8), yaw);
    let cab = p + d * 0.7 + n * 0.75;
    f.bx_yaw(g, Matte, cab.x, y + 2.9, cab.y, Vec3::new(1.2, 1.4, 0.95), body, yaw);
    f.bx_yaw(g, Glass, cab.x + d.x * 0.4, y + 3.0, cab.y + d.y * 0.4, Vec3::new(0.5, 1.0, 0.9), c.palette.glass_dark, yaw);
    let pivot = f.at2(p + d * 1.2 - n * 0.4, y + 2.1);
    let steel = rgba(mul(body, 0.95));
    match reach {
        Some((target, ty)) => {
            // Stop the crusher just short of the wall.
            let to = target - (target - p).normalize_or_zero() * 0.8;
            let tip = f.at2(to, ty);
            let span = (tip - pivot).length();
            let elbow = pivot.lerp(tip, 0.45) + Vec3::Y * (span * 0.28).max(1.5);
            g.part(Matte).tube(pivot, elbow, 0.32, 6, steel);
            g.part(Matte).tube(elbow, tip, 0.24, 6, steel);
            g.part(Matte).tube(pivot + Vec3::Y * 0.3, elbow - (elbow - pivot).normalize_or_zero() * 2.0, 0.09, 5, rgba(c.palette.steel));
            // Crusher jaws.
            g.part(Metal).boxed(tip - Vec3::Y * 0.4, Vec3::new(0.7, 1.1, 0.5), f.yaw() + yaw, rgba(dark));
            g.part(Metal).boxed(tip - Vec3::Y * 0.9 + f.dir3(d) * 0.2, Vec3::new(0.25, 0.6, 0.45), f.yaw() + yaw + 0.4, rgba(dark));
        }
        None => {
            let elbow = pivot + f.dir3(d) * 2.6 + Vec3::Y * 1.6;
            let tip = pivot + f.dir3(d) * 4.0 - Vec3::Y * 1.2;
            g.part(Matte).tube(pivot, elbow, 0.2, 6, steel);
            g.part(Matte).tube(elbow, tip, 0.16, 6, steel);
            let bucket = if rng.random_bool(0.5) { 0.5 } else { 0.7 };
            g.part(Metal).boxed(tip, Vec3::new(0.7, bucket, 0.8), f.yaw() + yaw, rgba(dark));
        }
    }
}

/// A heap of broken concrete, brick and bent steel.
fn rubble_heap(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, r: f32, concrete: [f32; 3]) {
    let f = &c.frame;
    let rot = rng.random_range(0.0..1.0);
    let bottom = fit_inside(c, &ngon(p.x, p.y, r, 8, rot));
    if bottom.len() < 3 {
        return;
    }
    let cen = poly_center(&bottom);
    let col = mix(concrete, pick(rng, &c.palette.brick), rng.random_range(0.0..0.5));
    loft(g, f, Concrete, &bottom, &ngon(cen.x, cen.y, r * 0.3, 8, rot + 0.2), 0.0, r * 0.5, col);
    for _ in 0..3 {
        let q = cen + Vec2::new(rng.random_range(-0.5..0.5), rng.random_range(-0.5..0.5)) * r;
        if point_in_polygon(q, &bottom) {
            let yaw = rng.random_range(0.0..std::f32::consts::TAU);
            f.bx_yaw(g, Concrete, q.x, r * 0.35, q.y, Vec3::new(0.9, 0.35, 0.6), mul(concrete, 1.1), yaw);
        }
    }
    if rng.random_bool(0.6) {
        let a = f.at2(cen, r * 0.3);
        let b = f.at2(cen + Vec2::new(rng.random_range(-0.6..0.6), rng.random_range(-0.6..0.6)) * r, r * 0.5 + 0.8);
        g.part(Rust).tube(a, b, 0.03, 4, rgba(c.palette.rust));
    }
}

/// A tipper lorry with its body heaped with rubble.
fn dump_truck(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng, p: Vec2, yaw: f32, concrete: [f32; 3]) {
    let f = &c.frame;
    let col = pick(rng, &[[0.85, 0.55, 0.1], [0.75, 0.2, 0.1], [0.3, 0.35, 0.4]]);
    vehicle(g, f, c.palette, rng, p, 0.0, yaw, Vehicle::Truck, col);
    let w = f.to_world(p.x, p.y);
    let a = f.yaw() + yaw;
    let (sn, cs) = a.sin_cos();
    let at = |dx: f32, y: f32| Vec3::new(w.x + dx * cs, y, w.y + dx * sn);
    // Steel tipper body over the bed, and the load showing over its sides.
    g.part(Metal).boxed(at(-1.8, 2.3), Vec3::new(4.2, 1.2, 2.3), a, rgba(mul(col, 0.8)));
    g.part(Concrete).boxed(at(-1.8, 3.0), Vec3::new(3.8, 0.4, 2.0), a, rgba(concrete));
    g.part(Concrete).boxed(at(-2.2, 3.3), Vec3::new(1.6, 0.4, 1.2), a + 0.3, rgba(mul(concrete, 0.9)));
}
