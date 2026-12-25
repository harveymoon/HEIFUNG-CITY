//! [r46-estates] The ground of an estate. Its garden, path and gate are laid
//! out once for all of it, in one frame every plot shares ([`Plot`]), and
//! each plot draws what lies on its own ground: so the lawn, the path and
//! the rows of trees run on across the lot lines and nothing is drawn
//! twice. Along the gate's street the shops, a floor high, in front of the
//! towers; elsewhere a wall. A plot whose turn has not come is bare ground
//! behind a fence that sells the homes to be built on it.

use super::super::kit::{self, clip_box, hedge, hoarding, rail_fence, HOARDING_H};
use super::super::{construction, estates, shopfronts, Face};
use super::*;
use crate::surface::Lod;
use nd_sim::housing::layout::{DRIVE, GATE, WALK};
use nd_sim::zoning::{clip_halfplane, point_in_polygon};

/// Half the width of a path to a door, m.
const DOOR: f32 = 1.2;
/// The ball court of a deep garden, m along its hoops and across.
const COURT: Vec2 = Vec2::new(18.0, 9.4);
/// How far down that is set from where a vacant lot's lies, m.
const COURT_SINK: f32 = 0.11;
/// Trees off the paths stand about this far apart, m.
const GROVE: f32 = 11.5;
/// The forecourt between the shops and the street, m, and the room left in
/// front of a lobby.
const FORECOURT: f32 = 2.5;
const LOBBY: f32 = 2.7;
/// A shop row's height, m: under the first apartments' windows.
const SHOP_H: f32 = 3.95;

/// Heights of the flat layers, one over the other, m.
const LAWN_Y: f32 = 0.03;
const YARD_Y: f32 = 0.046;
const APRON_Y: f32 = 0.052;
const DRIVE_Y: f32 = 0.058;
const PATH_Y: f32 = 0.064;
const WALK_Y: f32 = 0.07;

/// What an edge of a plot runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Street,
    /// Somebody else's ground.
    Outer,
    /// Another plot of the estate.
    Inner,
    /// The way in through the gate, on a plot that is a building site.
    Drive,
}

/// Does `p` (world), on the edge of a plot, lie on the estate's own outline?
pub(super) fn outside(e: &HousingEstate, p: Vec2) -> bool {
    distance_to_boundary(p, &e.site) < 0.7
}

/// One plot in the frame the whole estate shares: the origin where the
/// garden's path begins, `u` along the rows, `v` away from the gate's
/// street. (A house's plot keeps its own lot's frame.)
#[derive(Clone)]
pub(super) struct Plot<'a> {
    c: Ctx<'a>,
    e: &'a HousingEstate,
    no: u8,
    /// This block's middle, and every block's, in that frame.
    at: Vec2,
    all: Vec<Vec2>,
    half: Vec2,
    /// How far the path runs along `u`.
    walk: f32,
    gate: [Vec2; 2],
    /// The playground, its middle and its radius, and the middle of the ball
    /// court, where the garden has them.
    play: Option<(Vec2, f32)>,
    hoops: Option<Vec2>,
    /// The design's colors.
    s: Scheme,
    /// One lawn, one shade of green.
    lawn: [f32; 3],
}

impl<'a> Plot<'a> {
    pub(super) fn new(lot: &Lot, finish: Finish<'a>, extras: &Extras<'a>, b: &BlockLook<'a>, block: &Block) -> Plot<'a> {
        let e = b.estate;
        let d = &e.design;
        let look = design(lot, finish, extras, b, KEPT);
        let s = Scheme::of(&look, &mut nd_sim::rng_for(look.seed, 13));
        let mut c = Ctx::new(lot, style_of(d.plan), LandUse::Residential, b.floors, d.tier, 1.0 - KEPT, mix_hash(d.seed, 0x6A2D), finish, extras);
        let own = c.frame;
        if !d.plan.is_house() {
            let shared = Frame { center: e.walk[0], width: own.width, depth: own.depth, ..Frame::along_street(block.facing) };
            let move_to = |p: Vec2| {
                let w = own.to_world(p.x, p.y);
                shared.to_local(w)
            };
            c.lot_poly = c.lot_poly.iter().map(|p| move_to(*p)).collect();
            c.kept = c.kept.iter().map(|p| move_to(*p)).collect();
            c.frame = shared;
        }
        let edges: Vec<[Vec2; 2]> = if extras.street_edges.is_empty() { vec![lot.front_edge] } else { extras.street_edges.to_vec() };
        c.street_edges = edges.iter().map(|e| e.map(|p| c.frame.to_local(p))).collect();
        let at = c.frame.to_local(block.at);
        c.poly = rect(at.x, at.y, d.half.x, d.half.y);
        let all = e.blocks.iter().map(|b| c.frame.to_local(b.at)).collect();
        let lawn = lot_lawn(mix([0.13, 0.25, 0.09], c.palette.foliage, 0.35), e.center());
        let mut p = Plot { walk: c.frame.to_local(e.walk[1]).x, gate: e.gate.map(|p| c.frame.to_local(p)), play: None, hoops: None, at, all, half: d.half, no: b.plot.no, e, s, lawn, c };
        if !d.plan.is_house() {
            let garden: Vec<Vec<Vec2>> = b.plots.iter().flatten().map(|l| l.iter().map(|q| p.c.frame.to_local(*q)).collect()).collect();
            (p.play, p.hoops) = (p.playground(&garden), p.court(&garden));
        }
        p
    }

    /// Its edges and what each runs along.
    fn sides(&self) -> Vec<(Face, Side)> {
        self.c
            .faces(&self.c.lot_poly)
            .into_iter()
            .filter(|f| f.len > 0.4)
            .map(|f| {
                let street = self.c.street_edges.iter().any(|[a, b]| (*b - *a).normalize_or_zero().dot(f.tangent).abs() > 0.94 && nd_sim::geom::project_on_segment(f.mid(), *a, *b).1.distance(f.mid()) < 0.8);
                let side = if street {
                    Side::Street
                } else if self.e.gateway().is_some() && f.out.x.abs() > 0.99 && ((f.mid().x - self.gate[0].x).abs() - GATE).abs() < 0.05 {
                    Side::Drive
                } else if outside(self.e, self.c.frame.to_world(f.mid().x, f.mid().y)) {
                    Side::Outer
                } else {
                    Side::Inner
                };
                (f, side)
            })
            .collect()
    }

    /// In the row on the gate's street (else along the street behind).
    fn front_row(&self) -> bool {
        self.at.y < 0.0
    }

    /// The wall toward its street and the one toward the garden (`v`).
    fn walls(&self) -> (f32, f32) {
        if self.front_row() { (self.at.y - self.half.y, self.at.y + self.half.y) } else { (self.at.y + self.half.y, self.at.y - self.half.y) }
    }

    /// The playground: in the gap across from the gate, its middle and its
    /// radius.
    fn playground(&self, garden: &[Vec<Vec2>]) -> Option<(Vec2, f32)> {
        let gap = self.all.iter().filter(|b| b.y > 0.0).map(|b| (b.x - self.gate[0].x).abs() - self.half.x).fold(f32::MAX, f32::min);
        let r = if gap == f32::MAX { 4.2 } else { (gap - 0.8).min(4.6) };
        let at = Vec2::new(self.gate[0].x, WALK + 1.0 + r);
        (r >= 2.6 && in_garden(garden, &ngon(at.x, at.y, r, 8, 0.0))).then_some((at, r))
    }

    /// The ball court, where the garden is deep enough for one: behind the
    /// building of the front row farthest from the gate, on its outer side,
    /// this side of the path or across it. Its middle; its hoops stand along
    /// `v`.
    fn court(&self, garden: &[Vec<Vec2>]) -> Option<Vec2> {
        let away = |b: &Vec2| (b.x - self.gate[0].x).abs();
        let b = self.all.iter().filter(|b| b.y < 0.0).max_by(|a, b| away(a).total_cmp(&away(b)))?;
        let u = b.x + (b.x - self.gate[0].x).signum() * (DOOR + 2.0 + COURT.y * 0.5);
        let half = Vec2::new(COURT.y, COURT.x) * 0.5;
        [-1.0f32, 1.0].into_iter().map(|q| Vec2::new(u, q * (WALK + 5.0 + half.y))).find(|at| {
            let clear = |b: &Vec2| (*at - *b).abs().cmpgt(self.half + half + Vec2::new(2.0, 3.0)).any();
            self.all.iter().all(clear) && in_garden(garden, &rect(at.x, at.y, half.x + 1.2, half.y + 1.2))
        })
    }

    /// Is `p` on this plot, `r` m clear of every building, path and drive,
    /// off the playground and the court?
    fn free(&self, p: Vec2, r: f32) -> bool {
        let played_on = self.play.is_some_and(|(q, rq)| p.distance(q) < rq + r.min(0.9)) || self.hoops.is_some_and(|q| (p - q).abs().cmplt(Vec2::new(COURT.y, COURT.x) * 0.5 + Vec2::splat(1.0 + r.min(1.5))).all());
        !played_on
            && point_in_polygon(p, &self.c.lot_poly)
            && self.all.iter().all(|b| {
                let q = (p - *b).abs();
                let clear = q.x > self.half.x + r || q.y > self.half.y + r;
                // The paths from its doors.
                clear && q.x > DOOR + r.min(0.8)
            })
            && !(p.y.abs() < WALK + r.min(0.7) && p.x > -1.0 && p.x < self.walk + 1.0)
            && !((p.x - self.gate[0].x).abs() < DRIVE + r.min(0.8) && p.y < WALK)
    }

    /// The part of the plot in a box of the shared frame.
    fn part(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> Vec<Vec2> {
        clip_box(&self.c.lot_poly, u0.min(u1), u0.max(u1), v0.min(v1), v0.max(v1))
    }

    fn lay(&self, g: &mut Geometry, s: Surface, poly: &[Vec2], y: f32, col: [f32; 3]) {
        if poly.len() >= 3 {
            ground_plain(g, &self.c.frame, s, poly, y, col);
        }
    }

    /// The gate stands on this plot.
    fn keeps_gate(&self) -> bool {
        self.e.gateway().is_some() && self.e.gatekeeper() == Some(self.no as usize - 1)
    }

    /// The plot as a building site: once the gate stands, the way in through
    /// it is left open for those who live there already.
    pub(super) fn fenced_off(&self) -> Plot<'a> {
        let mut site = self.clone();
        if self.front_row() && self.e.gateway().is_some() {
            let side = Vec2::new((self.at.x - self.gate[0].x).signum(), 0.0);
            site.c.lot_poly = clip_halfplane(&self.c.lot_poly, self.gate[0] + side * GATE, side);
        }
        site
    }

    /// Where the garden's ways come out on the street along `face`: the paths
    /// from the doors, the gate and the drive, and the walk, where a street
    /// was laid through the garden. The middle and half the width of each.
    fn openings(&self, face: &Face) -> Vec<(f32, f32)> {
        let (street, garden) = self.walls();
        let out = if self.front_row() { -1.0 } else { 1.0 };
        let (door, gate) = (self.at.x, self.gate[0]);
        let ways = [
            (Vec2::new(door, street), Vec2::new(door, street + out * 60.0), 1.9),
            (Vec2::new(door, garden), Vec2::new(door, 0.0), 1.9),
            (gate - Vec2::Y, gate + Vec2::Y, GATE),
            (gate + Vec2::Y, Vec2::new(gate.x, WALK), DRIVE + 0.4),
            (Vec2::ZERO, Vec2::new(self.walk, 0.0), WALK + 0.4),
        ];
        let mut gaps = Vec::new();
        for (a, b, half) in ways {
            let (d, off) = (b - a, a - face.mid());
            let across = face.tangent.perp_dot(d);
            if across.abs() < 0.3 * d.length() {
                continue;
            }
            // How far along the face, and along the way, they cross.
            let (t, k) = (off.perp_dot(d) / across, off.perp_dot(face.tangent) / across);
            if t.abs() < face.len * 0.5 + half && (-0.7..d.length() + 0.7).contains(&(k * d.length())) {
                gaps.push((t, half * d.length() / across.abs()));
            }
        }
        gaps
    }

    /// The highest `v` of its street's edge in front of the building, for
    /// the front row: where the forecourt begins.
    fn curb(&self) -> f32 {
        let near = self.part(self.at.x - self.half.x, self.at.x + self.half.x, -1000.0, self.at.y);
        self.c
            .faces(&near)
            .iter()
            .filter(|f| f.out.y < -0.7)
            .flat_map(|f| [f.a.y, f.b.y])
            .fold(f32::MIN, f32::max)
            .max(self.at.y - self.half.y - 30.0)
    }
}

// ── a finished block's plot ──────────────────────────────────────────────────

pub(super) fn finished(g: &mut Geometry, p: &Plot, extras: &Extras, b: &BlockLook) {
    let mut land = g.like();
    if p.e.design.plan.is_house() {
        yard_of_house(&mut land, p, b);
        settle(&mut land, b);
        g.append(&land);
        return;
    }
    let shops = if p.front_row() { b.plot.shops } else { 0 };
    ground_of(&mut land, p, shops > 0);
    planting(&mut land, p, shops > 0);
    edges(&mut land, p, shops > 0);
    settle(&mut land, b);
    g.append(&land);
    if shops > 0 {
        shop_row(g, p, extras, b, shops);
    }
    gate(g, p, b, true);
}

/// Lawn, forecourt, the apron around the building, the paths and the drive.
fn ground_of(g: &mut Geometry, p: &Plot, shops: bool) {
    let c = &p.c;
    let pal = c.palette;
    let paving = mul(pal.paving, 0.95);
    p.lay(g, Lawn, &c.lot_poly, LAWN_Y, p.lawn);
    let (street, garden) = p.walls();
    let out = if p.front_row() { -1.0 } else { 1.0 };
    // The forecourt to the shops is paved from the curb to the wall.
    if shops {
        let court = clip_halfplane(&c.lot_poly, Vec2::new(0.0, street), Vec2::new(0.0, out));
        p.lay(g, Pavers, &court, YARD_Y, mul(paving, 0.92));
    }
    let around = p.part(p.at.x - p.half.x - 1.4, p.at.x + p.half.x + 1.4, p.at.y - p.half.y - 1.4, p.at.y + p.half.y + 1.4);
    p.lay(g, Pavers, &around, APRON_Y, paving);
    if !shops {
        p.lay(g, Pavers, &p.part(p.at.x - DOOR, p.at.x + DOOR, street, street + out * 60.0), PATH_Y, mul(paving, 1.06));
    }
    p.lay(g, Pavers, &p.part(p.at.x - DOOR, p.at.x + DOOR, garden, 0.0), PATH_Y, mul(paving, 1.06));
    drive(g, p);
    let walk = p.part(0.0, p.walk, -WALK, WALK);
    p.lay(g, Pavers, &walk, WALK_Y, mix(paving, p.s.accent, 0.16));
    g.lod(Lod::Mid, |g| {
        // Stone edging along the path.
        for q in [-1.0f32, 1.0] {
            let line = p.part(0.0, p.walk, q * (WALK - 0.02), q * (WALK + 0.16));
            if line.len() >= 3 {
                extrude(g, &c.frame, Stone, &line, 0.0, 0.11, mul(pal.stone, 0.95));
            }
        }
    });
}

/// The way in from the gate to the garden's path.
fn drive(g: &mut Geometry, p: &Plot) {
    let drive = p.part(p.gate[0].x - DRIVE, p.gate[0].x + DRIVE, p.gate[0].y - 20.0, WALK);
    p.lay(g, Asphalt, &drive, DRIVE_Y, mul(p.c.palette.paving, 0.42));
}

/// Trees along the path, benches and lamps between them, hedges at the
/// buildings' feet, a playground across from the gate.
fn planting(g: &mut Geometry, p: &Plot, shops: bool) {
    let c = &p.c;
    let (f, pal) = (&c.frame, c.palette);
    let leaf = |i: i32| mul(pal.foliage, 0.88 + 0.2 * p.s.u(0x1EAF + i as u64));
    let step = 6.6;
    let n = (p.walk / step).round().max(1.0) as i32;
    let step = p.walk / n as f32;
    let along_street = f.yaw();
    for i in 0..n {
        let u = (i as f32 + 0.5) * step;
        for q in [-1.0f32, 1.0] {
            let at = Vec2::new(u, q * (WALK + 2.0));
            // As wide as the garden lets it grow.
            let room = p.all.iter().map(|b| ((at.y - b.y).abs() - p.half.y).max((at.x - b.x).abs() - p.half.x)).fold(9.0f32, f32::min) - 0.7;
            let r = room.min(3.2);
            if r > 1.1 && p.free(at, 1.2) {
                tree_in(g, f, pal, at, 4.6 + 1.6 * p.s.u(0x7EE + i as u64), (r / LOT_CROWN).min(6.4), leaf(i));
            }
            // A bench or a lamp by the path, halfway to the next tree.
            let by = Vec2::new(u + step * 0.5, q * (WALK + 0.65));
            if !p.free(by, 0.3) {
                continue;
            }
            let w = f.to_world(by.x, by.y);
            match (i + (q > 0.0) as i32) % 3 {
                0 => lamp_post_in(g, c, by, 3.6, mul(pal.lamp, 1.1)),
                1 => {
                    bench_world(g, w, along_street + if q > 0.0 { 0.0 } else { std::f32::consts::PI }, pal.wood, mul(pal.steel, 0.5));
                    // A flower bed behind it, between the two trees.
                    let (u0, u1) = (by.x - step * 0.5 + 1.1, by.x + step * 0.5 - 1.1);
                    let (v0, v1) = (q * (WALK + 1.35), q * (WALK + 2.45));
                    let bed = p.part(u0, u1, v0, v1);
                    if bed.len() >= 3 && [(u0, v0), (u1, v0), (u1, v1), (u0, v1)].iter().all(|(u, v)| p.free(Vec2::new(*u, *v), 0.25)) {
                        p.lay(g, Mulch, &bed, YARD_Y, mul(pal.dirt, 0.75));
                    }
                }
                _ => g.lod(Lod::Mid, |g| bin_world(g, w, [0.16, 0.24, 0.19])),
            }
        }
    }
    // A deep garden has more of them, farther apart, off the paths.
    let edge: Vec<Face> = p.sides().into_iter().filter(|(_, s)| *s != Side::Inner).map(|(f, _)| f).collect();
    let n = (p.walk / GROVE).round().max(1.0) as i32;
    for k in 1..4i32 {
        for i in 0..=n {
            for q in [-1.0f32, 1.0] {
                let h = |s: u64| p.s.u(0x6E0 + (((k * 64 + i) as u64) << 3 | (q > 0.0) as u64) * 7 + s) - 0.5;
                let at = Vec2::new((i as f32 + 0.25 * (k & 1) as f32) * p.walk / n as f32, q * (WALK + 2.0 + k as f32 * GROVE)) + Vec2::new(h(0), h(1)) * 4.0;
                if h(2) < 0.3 && p.free(at, 4.0) && edge.iter().all(|f| nd_sim::geom::project_on_segment(at, f.a, f.b).1.distance(at) > 3.0) {
                    tree_in(g, f, pal, at, 5.0 + 2.0 * h(3), 6.0, leaf(k * 31 + i));
                }
            }
        }
    }
    // Trees in the gaps between the buildings of a row, and along the
    // street where there are no shops.
    for b in &p.all {
        for q in [-1.0f32, 1.0] {
            let u = b.x + q * (p.half.x + 3.4);
            for v in [-4.0f32, 4.0] {
                let at = Vec2::new(u, b.y + v);
                let near = p.all.iter().any(|o| (at.x - o.x).abs() < p.half.x + 3.0 && (at.y - o.y).abs() < p.half.y + 1.0);
                if !near && p.free(at, 2.6) && distance_to_boundary(at, &c.lot_poly) > 1.5 {
                    tree_in(g, f, pal, at, 4.4, 5.2, leaf(q as i32 + 7));
                }
            }
        }
    }
    let (street, garden) = p.walls();
    let out = if p.front_row() { -1.0 } else { 1.0 };
    // Clipped hedges along the walls, open at the doors.
    for (v, d) in [(garden, -out), (street, out)] {
        if shops && d == out {
            continue;
        }
        for q in [-1.0f32, 1.0] {
            let (a, b) = (Vec2::new(p.at.x + q * 3.6, v + d * 1.9), Vec2::new(p.at.x + q * (p.half.x - 0.6), v + d * 1.9));
            if p.c.all_inside(&[a, b]) && p.free(a, 0.4) && p.free(b, 0.4) {
                hedge(g, c, a, b, 0.75, 0.8, mul(pal.foliage, 0.85));
            }
        }
    }
    // What lies on two plots is drawn by the one its middle is on.
    let mine = |at: Vec2| point_in_polygon(at + Vec2::new(-0.01, 0.0), &c.lot_poly);
    if let Some((at, r)) = p.play.filter(|x| mine(x.0)) {
        super::super::park_playground(g, &mut nd_sim::rng_for(p.e.design.seed, 0x91A), f.to_world(at.x, at.y), r, f.yaw() - std::f32::consts::FRAC_PI_2, c.tier, pal);
    }
    if let Some(at) = p.hoops.filter(|at| mine(*at)) {
        let mut one = g.like();
        crate::vacant::ball_court(&mut one, f.to_world(at.x, at.y), f.inward, COURT.x, COURT.y, pal, p.e.design.seed);
        // (Drawn for a vacant lot, over its paving.)
        for (_, m) in one.meshes_mut() {
            m.positions.iter_mut().for_each(|p| p[1] -= COURT_SINK);
        }
        g.append(&one);
    }
}

/// Does `shape` lie in the garden, the estate's plots together? (Two of them
/// may miss each other by a hair.) A street laid through it has taken a strip
/// of them.
fn in_garden(garden: &[Vec<Vec2>], shape: &[Vec2]) -> bool {
    shape.iter().all(|q| garden.iter().any(|l| point_in_polygon(*q, l) || distance_to_boundary(*q, l) < 0.1))
}

/// Stretches of a run `len` long left standing by `gaps` (middle, half
/// width).
fn runs(len: f32, gaps: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut cuts: Vec<(f32, f32)> = gaps.iter().map(|(t, w)| (t - w, t + w)).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut from) = (Vec::new(), -len * 0.5);
    for (a, b) in cuts {
        if a - from > 0.6 {
            out.push((from, a.min(len * 0.5)));
        }
        from = from.max(b);
    }
    if len * 0.5 - from > 0.6 {
        out.push((from, len * 0.5));
    }
    out
}

/// The estate's boundary: a low wall with a railing along a street, open
/// where its paths and the drive come out, a plastered wall toward the
/// neighbors.
fn edges(g: &mut Geometry, p: &Plot, shops: bool) {
    let c = &p.c;
    let f = &c.frame;
    let wall = mix(p.s.pale, p.s.wall, 0.4);
    let out = if p.front_row() { -1.0 } else { 1.0 };
    for (face, side) in p.sides() {
        // Where the street runs past the shops it stays open.
        let own_street = side == Side::Street && face.out.y * out > 0.5;
        if side == Side::Inner || (own_street && shops) {
            continue;
        }
        let gaps = if side == Side::Street { p.openings(&face) } else { Vec::new() };
        for (a, b) in runs(face.len, &gaps) {
            let len = b - a;
            let n = (len / 3.4).ceil().max(1.0) as i32;
            // In bays between its posts, each at the height of the ground.
            let bay = len / n as f32;
            let bays: Vec<f32> = (0..n).map(|i| a + (i as f32 + 0.5) * bay).collect();
            if side == Side::Street {
                for t in &bays {
                    face.bx(g, f, Stone, *t, 0.32, -0.3, Vec3::new(bay, 0.64, 0.3), p.s.base);
                }
                for i in 0..=n {
                    face.bx(g, f, Stone, a + bay * i as f32, 0.95, -0.3, Vec3::new(0.42, 1.9, 0.42), p.s.base);
                }
                g.lod(Lod::Mid, |g| {
                    for (t, y) in bays.iter().flat_map(|t| [(t, 0.86f32), (t, 1.66)]) {
                        face.bx(g, f, Matte, *t, y, -0.3, Vec3::new(bay, 0.05, 0.05), CHARCOAL);
                    }
                });
                g.lod(Lod::Near, |g| {
                    for i in 0..(len / 0.22) as i32 {
                        face.bx(g, f, Matte, a + (i as f32 + 0.5) * 0.22, 1.22, -0.3, Vec3::new(0.022, 1.16, 0.022), CHARCOAL);
                    }
                });
            } else {
                for t in &bays {
                    face.bx(g, f, Plaster, *t, 1.05, -0.2, Vec3::new(bay, 2.1, 0.2), wall);
                }
                g.lod(Lod::Mid, |g| {
                    for t in &bays {
                        face.bx(g, f, Concrete, *t, 2.13, -0.2, Vec3::new(bay, 0.09, 0.32), mul(wall, 0.85));
                    }
                    for i in 0..=n {
                        face.bx(g, f, Plaster, a + bay * i as f32, 1.08, -0.2, Vec3::new(0.34, 2.16, 0.3), mul(wall, 0.95));
                    }
                });
            }
        }
    }
}

/// The estate's gate on the street, on the plot that keeps it whatever stands
/// there, and the guard's hut where the block is `finished` and leaves room.
pub(super) fn gate(g: &mut Geometry, p: &Plot, b: &BlockLook, finished: bool) {
    if !p.keeps_gate() {
        return;
    }
    stand(g, b, p.c.frame.to_world(p.gate[0].x, p.gate[0].y), |g| {
        arch(g, p);
        if finished && (p.gate[0].x - p.at.x) - p.half.x > DRIVE + 3.9 {
            gatehouse(g, &p.c, Vec2::new(p.gate[0].x - DRIVE - 1.7, p.at.y - p.half.y + 1.6), 0.0, p.s.pale);
        }
    });
}

/// Two piers and a beam with the estate's name on both sides, the barrier
/// across the way in.
fn arch(g: &mut Geometry, p: &Plot) {
    let c = &p.c;
    let (f, pal) = (&c.frame, c.palette);
    let at = p.gate[0] + Vec2::new(0.0, 0.9);
    let line = Face::new(at + Vec2::new(-GATE, 0.0), at + Vec2::new(GATE, 0.0), Vec2::new(0.0, -1.0));
    let fancy = p.e.design.plan == BlockPlan::Luxe;
    let old = p.e.design.plan == BlockPlan::Walkup;
    let stone = if fancy { mix(p.s.pale, [0.80, 0.77, 0.70], 0.5) } else { p.s.base };
    let (h, beam) = if fancy { (4.6, 1.3) } else { (4.2, 1.35) };
    for q in [-1.0f32, 1.0] {
        line.bx(g, f, Stone, q * (GATE - 0.5), (h - FOOTING) * 0.5, 0.0, Vec3::new(1.0, h + FOOTING, 1.0), stone);
        g.lod(Lod::Mid, |g| {
            line.bx(g, f, Stone, q * (GATE - 0.5), (0.7 - FOOTING) * 0.5, 0.0, Vec3::new(1.16, 0.7 + FOOTING, 1.16), mul(stone, 0.8));
            line.bx(g, f, Stone, q * (GATE - 0.5), h - 0.1, 0.0, Vec3::new(1.14, 0.16, 1.14), mul(p.s.pale, 0.95));
        });
    }
    let board = if fancy { stone } else { p.s.accent };
    line.bx(g, f, if fancy { Stone } else { Tile }, 0.0, h + beam * 0.5, 0.0, Vec3::new(GATE * 2.0 + 0.5, beam, 0.8), board);
    if old {
        // A tiled roof over the beam, turned up at the ends.
        let low = rect(at.x, at.y, GATE + 0.9, 1.1);
        let high = rect(at.x, at.y, GATE + 0.5, 0.1);
        loft(g, f, ClayTile, &low, &high, h + beam + 0.05, h + beam + 0.95, [0.13, 0.15, 0.15]);
    } else {
        line.bx(g, f, Concrete, 0.0, h + beam + 0.09, 0.0, Vec3::new(GATE * 2.0 + 0.9, 0.18, 1.2), p.s.pale);
    }
    let name = p.e.name.to_uppercase();
    let ink = mul(pal.window_warm, 1.6);
    for side in [line, line.reversed()] {
        super::super::eatout::face_words(g, c, &side, 0.0, h + beam * 0.5, 0.43, GATE * 2.0 - 0.5, 0.72, &name, Glow, ink, 0.16, 0.0);
    }
    // Lamps under the beam and the barrier across the way in.
    for q in [-1.0f32, 1.0] {
        f.flat(g, Glow, at.x + q * 1.5, h - 0.012, at.y, 0.7, 0.2, 0.0, mul(pal.lamp, 0.9));
        let m = g.part(Glow);
        let (n, v) = (m.indices.len(), m.normals.len());
        m.indices[n - 6..].chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
        m.normals[v - 4..].iter_mut().for_each(|x| *x = [0.0, -1.0, 0.0]);
    }
    let ped = at + Vec2::new(-GATE + 1.35, 1.1);
    f.bx(g, Metal, ped.x, 0.55, ped.y, Vec3::new(0.36, 1.1, 0.36), [0.78, 0.60, 0.10]);
    g.lod(Lod::Mid, |g| {
        let n = 7;
        let len = GATE * 2.0 - 2.4;
        for i in 0..n {
            let x = |k: i32| ped.x + 0.2 + len * k as f32 / n as f32;
            let col = if i % 2 == 0 { [0.62, 0.06, 0.05] } else { [0.82, 0.82, 0.79] };
            g.part(Matte).beam(f.at(x(i), 1.0, ped.y), f.at(x(i + 1), 1.0, ped.y), 0.09, rgba(col));
        }
    });
}

/// Shops whose doorsteps differ by less than this share one level, m.
const STEP: f32 = 0.12;

/// The shops at a block's foot: a row a floor high along the forecourt,
/// open in the middle for the lobby. Each shop hangs its own sign. Along a
/// street that climbs they step up with it, each level with its own doorstep.
fn shop_row(g: &mut Geometry, p: &Plot, extras: &Extras, b: &BlockLook, shops: u8) {
    let c = &p.c;
    let f = &c.frame;
    let wall = p.at.y - p.half.y;
    let front = p.curb() + FORECOURT;
    let walkup = p.e.design.plan == BlockPlan::Walkup;
    // The walk-up's balconies stand over its row, its wall behind them.
    let back = if walkup { wall + 1.15 } else { wall + 0.05 };
    if back - front < 1.2 {
        return;
    }
    let strip = p.part(-1000.0, 1000.0, front, wall);
    if strip.is_empty() {
        return;
    }
    let (lo, hi) = bounds(&strip);
    let g0 = p.gate[0].x;
    // As wide as the plot, but not across the gate.
    let (mut u0, mut u1) = (lo.x + 0.12, hi.x - 0.12);
    if g0 > p.at.x {
        u1 = u1.min(g0 - GATE - 0.15);
    } else {
        u0 = u0.max(g0 + GATE + 0.15);
    }
    if walkup {
        (u0, u1) = (u0.max(p.at.x - p.half.x), u1.min(p.at.x + p.half.x));
    }
    let rows: Vec<(f32, f32)> = if walkup { vec![(u0, u1)] } else { vec![(u0, p.at.x - LOBBY), (p.at.x + LOBBY, u1)] };
    let units: Vec<usize> = extras.units.iter().enumerate().filter(|(_, u)| u.shopfront).map(|(i, _)| i).collect();
    let each = (shops as usize).div_ceil(rows.len());
    let mut next = 0;
    for (u0, u1) in rows {
        let w = (u1 - u0) / each as f32;
        let mut i = 0;
        while i < each && u1 - u0 >= 3.0 {
            let doorstep = |i: usize| f.to_world(u0 + (i as f32 + 0.5) * w, front);
            let level = b.height_at(doorstep(i));
            let n = (i..each).take_while(|&k| (b.height_at(doorstep(k)) - level).abs() < STEP).count().max(1);
            let run = Shops { u: (u0 + i as f32 * w, u0 + (i + n) as f32 * w), v: (front, back), first: next + i, n, units: &units };
            stand(g, b, doorstep(i), |g| run.draw(g, p, extras));
            i += n;
        }
        next += each;
    }
    // Bollards keep cars off the forecourt.
    let n = ((u1 - u0) / 2.4) as i32;
    for i in 0..=n {
        let q = Vec2::new(u0 + (u1 - u0) * i as f32 / n.max(1) as f32, p.curb() + 0.45);
        if point_in_polygon(q, &c.lot_poly) {
            let at = f.to_world(q.x, q.y);
            stand(g, b, at, |g| g.lod(Lod::Mid, |g| bollard_world(g, at, [0.33, 0.33, 0.32])));
        }
    }
}

/// Shops side by side under one roof: where they stand (`u` along the
/// street, `v` from their fronts to the wall behind), the number of the first
/// and how many, and the units of the building that are shops.
struct Shops<'a> {
    u: (f32, f32),
    v: (f32, f32),
    first: usize,
    n: usize,
    units: &'a [usize],
}

impl Shops<'_> {
    fn draw(&self, g: &mut Geometry, p: &Plot, extras: &Extras) {
        let c = &p.c;
        let (f, pal) = (&c.frame, c.palette);
        let ((a, b), (front, back)) = (self.u, self.v);
        let body = mix(p.s.pale, p.s.wall, 0.5);
        extrude(g, f, Plaster, &rect((a + b) * 0.5, (front + back) * 0.5, (b - a) * 0.5, (back - front) * 0.5), -FOOTING, SHOP_H, body);
        let line = Face::new(Vec2::new(a, front), Vec2::new(b, front), Vec2::new(0.0, -1.0));
        let w = line.len / self.n as f32;
        let mut slots = Vec::new();
        for i in 0..self.n {
            // Numbered from the left, as one walks past.
            let t = (i as f32 + 0.5 - self.n as f32 * 0.5) * w;
            let no = self.first + i;
            let unit = self.units.get(no).copied();
            let open = unit.is_some_and(|u| !extras.units[u].vacant());
            let gh = 2.85;
            line.glaze(g, c, t, gh * 0.5, 0.04, w - 0.4, gh, Pane::Dark);
            if open {
                let col = mul(pal.glow_colors.get(no % pal.glow_colors.len().max(1)).copied().unwrap_or(pal.window_warm), 0.6);
                line.glaze(g, c, t, gh * 0.5, 0.06, w - 0.5, gh * 0.94, Pane::Lit(mix(col, mul(pal.window_warm, 0.8), 0.5)));
            } else {
                line.decal(g, f, Metal, t, (gh - 0.33) * 0.5, 0.06, w - 0.5, gh - 0.33, [0.36, 0.37, 0.37]);
                g.lod(Lod::Near, |g| {
                    for j in 1..((gh - 0.33) / 0.3) as i32 {
                        line.decal(g, f, Matte, t, j as f32 * 0.3, 0.062, w - 0.5, 0.03, [0.2, 0.2, 0.2]);
                    }
                });
            }
            shopfronts::bay_dress(g, c, &line, t, w - 0.1, gh, if open { shopfronts::Bay::Open } else { shopfronts::Bay::Shut }, None);
            if let Some(u) = unit {
                slots.push((u, t, (w * 0.84).min(8.0)));
            }
            let h = mix_hash(p.e.design.seed ^ 0xA3, (p.no as u64) << 8 | no as u64);
            if open && h % 5 < 2 {
                g.lod(Lod::Mid, |g| shopfronts::shop_awning(g, c, &line, t, gh - 0.02, w - 0.5, h >> 8));
            }
        }
        line.bx(g, f, Panel, 0.0, 3.35, 0.05, Vec3::new(line.len, 0.95, 0.12), mul(p.s.accent, 0.75));
        shopfronts::draw_signs(g, c, &line, &slots, extras.units, extras.shop_marks, mix_hash(p.e.design.seed, p.no as u64), 0.2);
        // Their roof: a coping, condensers.
        line.bx(g, f, Concrete, 0.0, SHOP_H + 0.14, -0.1, Vec3::new(line.len + 0.1, 0.3, 0.5), mul(body, 0.9));
        for (u, q) in [(a, -1.0f32), (b, 1.0)] {
            f.bx(g, Concrete, u - q * 0.12, SHOP_H + 0.13, (front + back) * 0.5, Vec3::new(0.24, 0.26, back - front), mul(body, 0.9));
        }
        if p.e.design.plan != BlockPlan::Walkup {
            g.lod(Lod::Mid, |g| {
                for i in 0..self.n {
                    let u = a + (i as f32 + 0.5) * w;
                    chiller(g, c, Vec2::new(u, back - 1.7), SHOP_H, 1.5, 0.9, 0.0, mul(pal.steel, 0.8));
                }
            });
        }
    }
}

// ── a house's plot ───────────────────────────────────────────────────────────

/// A subdivision's plot: an open lawn to the street, the drive to the
/// garage, a tree the developer planted, a board fence behind.
fn yard_of_house(g: &mut Geometry, p: &Plot, b: &BlockLook) {
    let c = &p.c;
    let (f, pal) = (&c.frame, c.palette);
    p.lay(g, Lawn, &c.lot_poly, LAWN_Y, p.lawn);
    let q = if mirrored(b) { -1.0 } else { 1.0 };
    let curb = c.lot_poly.iter().map(|v| v.y).fold(f32::MAX, f32::min);
    // The drive, a car on some.
    let gu = p.at.x + q * super::low::GARAGE_DOOR;
    let door = p.at.y - 3.8;
    let drive = p.part(gu - 1.55, gu + 1.55, curb - 1.0, door + 0.1);
    p.lay(g, Concrete, &drive, DRIVE_Y, mul(pal.paving, 0.95));
    let mut rng = nd_sim::rng_for(mix_hash(p.e.design.seed, p.no as u64), 0xCA2);
    if rng.random_bool(0.55) {
        estates::car(g, c, &mut rng, Vec2::new(gu, (curb + door) * 0.5), std::f32::consts::FRAC_PI_2, None);
    }
    // The path from the drive to the front door.
    let du = p.at.x + q * super::low::door_at(p.e.design.seed);
    let porch = p.at.y - p.half.y;
    let path = p.part(du, gu - q * 1.55, porch - 1.4, porch - 0.4);
    p.lay(g, Pavers, &path, PATH_Y, mul(pal.paving, 1.12));
    let step = p.part(du - 0.6, du + 0.6, porch - 0.5, p.at.y - 4.2);
    p.lay(g, Pavers, &step, PATH_Y, mul(pal.paving, 1.12));
    // The same young tree on every front lawn, one behind the house.
    let front_tree = Vec2::new(p.at.x - q * 3.4, curb + 2.6);
    if distance_to_boundary(front_tree, &c.lot_poly) > 1.2 && point_in_polygon(front_tree, &c.lot_poly) && !c.near_kept(front_tree, 3.0) {
        tree_in(g, f, pal, front_tree, 3.6, 3.4, pal.foliage);
    }
    let back = c.lot_poly.iter().map(|v| v.y).fold(f32::MIN, f32::max);
    let shade = Vec2::new(p.at.x + q * 2.8, (p.at.y + p.half.y + back) * 0.5 + 0.8);
    if back - p.at.y - p.half.y > 7.0 && distance_to_boundary(shade, &c.lot_poly) > 2.4 && !c.near_kept(shade, 4.0) {
        tree_in(g, f, pal, shade, 5.2, 5.0, mul(pal.foliage, 0.92));
    }
    let (a, b) = (Vec2::new(p.at.x - q * 1.6, porch - 0.35), Vec2::new(p.at.x - q * 4.6, porch - 0.35));
    if (a.x - du).abs() > 1.2 && c.all_inside(&[a, b]) {
        hedge(g, c, a, b, 0.6, 0.7, mul(pal.foliage, 0.8));
    }
    // Board fences behind the front of the house.
    let line = p.at.y - 0.5;
    let wood = mix(pal.wood, [0.42, 0.37, 0.30], 0.5);
    for (face, side) in p.sides() {
        if side == Side::Street && face.out.y < -0.5 {
            continue;
        }
        let (a, b) = (face.at(-face.len * 0.5, -0.16), face.at(face.len * 0.5, -0.16));
        // Only the stretch behind the line.
        let (a, b) = if a.y < line && b.y < line {
            continue;
        } else if a.y < line {
            (a.lerp(b, (line - a.y) / (b.y - a.y)), b)
        } else if b.y < line {
            (a, b.lerp(a, (line - b.y) / (a.y - b.y)))
        } else {
            (a, b)
        };
        // A fence between two of them stands once.
        if side == Side::Inner && face.out.x > 0.0 {
            continue;
        }
        for (a, b) in c.kept_runs(a, b, 1.1) {
            let run = Face::new(a, b, face.out);
            run.bx(g, f, Wood, 0.0, 0.88, 0.0, Vec3::new(run.len, 1.72, 0.05), wood);
            g.lod(Lod::Mid, |g| rail_fence(g, c, a, b, 1.8, mul(wood, 0.85)));
        }
    }
    g.lod(Lod::Mid, |g| {
        let at = Vec2::new(gu - q * 2.0, curb + 0.7);
        if point_in_polygon(at, &c.lot_poly) {
            crate::props::mailbox(g, f.to_world(at.x, at.y), f.yaw(), [0.10, 0.10, 0.11]);
        }
    });
    if p.no == 1 {
        house_sign(g, p);
    }
}

/// The subdivision's name on a low stone wall at its first corner.
fn house_sign(g: &mut Geometry, p: &Plot) {
    let c = &p.c;
    let f = &c.frame;
    let (corner, inner) = (p.gate[0], p.gate[1]);
    let away = (p.at - corner).x.signum();
    let at = Vec2::new(corner.x + away * 2.5, corner.y + (inner - corner).y.signum() * 1.3);
    let line = Face::new(at - Vec2::new(1.9, 0.0), at + Vec2::new(1.9, 0.0), Vec2::new(0.0, -1.0));
    if !c.all_inside(&[line.a, line.b]) {
        return;
    }
    let stone = mul(c.palette.stone, 0.75);
    line.bx(g, f, Stone, 0.0, 0.62, 0.0, Vec3::new(3.6, 1.24, 0.42), stone);
    line.bx(g, f, Stone, 0.0, 1.29, 0.0, Vec3::new(3.8, 0.12, 0.56), mul(stone, 1.25));
    for q in [-1.0f32, 1.0] {
        line.bx(g, f, Stone, q * 1.9, 0.78, 0.0, Vec3::new(0.6, 1.56, 0.6), mul(stone, 0.9));
    }
    for side in [line, line.reversed()] {
        super::super::eatout::face_words(g, c, &side, 0.0, 0.93, 0.225, 3.0, 0.42, &p.e.name.to_uppercase(), Matte, [0.80, 0.78, 0.70], 0.15, 0.0);
    }
    // Low plants at its foot, under the letters.
    for u in [-1.35f32, -0.45, 0.45, 1.35] {
        let w = line.at(u, 0.62);
        crate::trees::shrub(g, f.to_world(w.x, w.y), 0.0, 0.34, 0.3, mul(c.palette.foliage, 0.9));
    }
}

// ── a plot going up, or waiting ──────────────────────────────────────────────

/// A block under construction. Its turn not come: bare ground behind a
/// fence. Started: a building site like any other, the frame going up in
/// the shape of the design, the netting in the estate's color.
pub(super) fn going_up(g: &mut Geometry, p: &Plot, site_ctx: &Ctx, rng: &mut nd_sim::SimRng, extras: &Extras, b: &BlockLook, progress: f32) {
    if p.front_row() && b.estate.gateway().is_some() {
        let way = p.part(p.gate[0].x - GATE, p.gate[0].x + GATE, -1000.0, 1000.0);
        p.lay(g, Dirt, &way, 0.02, mul(p.c.palette.gravel, 0.9));
        drive(g, p);
    }
    let p = &p.fenced_off();
    if b.held && progress < 0.02 {
        waiting(g, p, rng);
        sales_board(g, p);
        return;
    }
    let Some(c) = site(p, site_ctx, b) else { return };
    construction::construction_site_by(g, &c, rng, progress, extras);
    super::super::age_paint(g, &c, None);
    // A frame the money ran out on has stood in the rain.
    if b.held || super::super::weathered(style_of(b.estate.design.plan), c.tier, c.wear) {
        g.weather();
    }
    if p.keeps_gate() {
        sales_board(g, p);
    }
}

/// The site of block `b` on its plot, for the frame that goes up or comes
/// down there. It stands where the block will, in the lot's own frame (`on`):
/// the site's gate is on its own street.
pub(super) fn site<'a>(p: &Plot, on: &Ctx<'a>, b: &BlockLook) -> Option<Ctx<'a>> {
    let block = b.block()?;
    let d = &b.estate.design;
    let turn = Frame { center: block.at, ..Frame::along_street(block.facing) };
    let st = Stand { o: Vec2::ZERO, k: 1.0 };
    let outline = match d.plan {
        BlockPlan::Tower => towers::tower_site(&st),
        BlockPlan::Slab => towers::slab_site(&st),
        BlockPlan::Luxe => towers::luxe_site(&st),
        BlockPlan::Walkup => super::low::walkup_site(&st),
        BlockPlan::House => super::low::house_site(&st).iter().map(|v| if mirrored(b) { Vec2::new(-v.x, v.y) } else { *v }).collect(),
    };
    let mut poly: Vec<Vec2> = outline.iter().map(|v| on.frame.to_local(turn.to_world(v.x, v.y))).collect();
    if nd_sim::zoning::polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let lot_poly = p.c.lot_poly.iter().map(|q| on.frame.to_local(p.c.frame.to_world(q.x, q.y))).collect();
    // On a site that stands still the crane does too: drawn, not slewed.
    Some(Ctx { poly, lot_poly, animated_cranes: on.animated_cranes && !b.held, ..on.clone() })
}

/// Bare ground behind a fence: rubble, weeds, a cabin.
fn waiting(g: &mut Geometry, p: &Plot, rng: &mut nd_sim::SimRng) {
    let c = &p.c;
    let pal = c.palette;
    p.lay(g, Dirt, &c.lot_poly, 0.02, pal.dirt);
    for _ in 0..4 {
        if let Some(q) = c.random_inside(rng, 3.0) {
            let patch = kit::clip_box(&ngon(q.x, q.y, rng.random_range(2.0..5.0), 7, rng.random_range(0.0..1.0)), -1e4, 1e4, -1e4, 1e4);
            if patch.iter().all(|v| point_in_polygon(*v, &c.lot_poly)) {
                p.lay(g, Dirt, &patch, 0.04, mul(pal.gravel, 0.9));
            }
        }
    }
    let phase = |q: Vec2| {
        let k = p.all.iter().enumerate().min_by(|a, b| a.1.distance_squared(q).total_cmp(&b.1.distance_squared(q))).map(|(i, _)| i);
        k.and_then(|k| p.e.blocks.get(k)).map_or(0, |b| b.phase)
    };
    let own = p.e.blocks.get(p.no as usize - 1).map_or(0, |b| b.phase);
    for (face, side) in p.sides() {
        // One fence around all that waits, not one around every plot.
        if side == Side::Inner && phase(face.at(0.0, 4.0)) == own {
            continue;
        }
        let run = Face::from_edge(face.at(-face.len * 0.5, -0.35), face.at(face.len * 0.5, -0.35));
        hoarding(g, c, rng, &run, None);
    }
    weeds(g, c, rng, &c.lot_poly, 14);
    for _ in 0..2 {
        if let Some(q) = c.random_inside(rng, 5.0) {
            kit::heap(g, c, q, rng.random_range(1.4..2.6), rng.random_range(0.6..1.2), mul(pal.gravel, 0.8));
        }
    }
}

/// The board that sells the homes, over the fence on the street.
fn sales_board(g: &mut Geometry, p: &Plot) {
    let c = &p.c;
    let f = &c.frame;
    let Some((face, _)) = p.sides().into_iter().filter(|(_, s)| *s == Side::Street).max_by(|a, b| a.0.len.total_cmp(&b.0.len)) else { return };
    let w = (face.len * 0.6).min(9.0);
    if w < 3.0 {
        return;
    }
    let (y0, h) = (HOARDING_H + 0.35, 3.4);
    let line = Face::from_edge(face.at(-face.len * 0.5, -0.7), face.at(face.len * 0.5, -0.7));
    for q in [-0.42f32, 0.0, 0.42] {
        line.bx(g, f, Matte, q * w, (y0 + h) * 0.5, -0.14, Vec3::new(0.16, y0 + h, 0.16), mul(c.palette.steel, 0.5));
    }
    line.bx(g, f, Panel, 0.0, y0 + h * 0.5, 0.0, Vec3::new(w, h, 0.12), p.s.accent);
    line.decal(g, f, Matte, 0.0, y0 + h * 0.15, 0.068, w, h * 0.3, mul(p.s.pale, 1.05));
    let d = &p.e.design;
    let words = |g: &mut Geometry, y: f32, th: f32, text: &str, s: Surface, col: [f32; 3]| {
        super::super::eatout::face_words(g, c, &line, 0.0, y, 0.076, w * 0.88, th, text, s, col, 0.16, 0.0);
    };
    words(g, y0 + h * 0.72, h * 0.24, &p.e.name.to_uppercase(), Matte, [0.86, 0.84, 0.78]);
    words(g, y0 + h * 0.45, h * 0.13, &format!("{} {}S - {} HOMES", p.e.blocks.len(), d.plan.unit().to_uppercase(), p.e.homes()), Matte, [0.80, 0.70, 0.42]);
    words(g, y0 + h * 0.15, h * 0.14, "HOMES ON SALE NOW", Matte, mul(p.s.accent, 0.7));
    g.lod(Lod::Mid, |g| {
        for q in [-0.35f32, 0.35] {
            line.bx(g, f, Matte, q * w, y0 + h + 0.2, 0.45, Vec3::new(0.08, 0.08, 1.0), CHARCOAL);
        }
    });
    for q in [-0.35f32, 0.35] {
        line.bx(g, f, Glow, q * w, y0 + h + 0.14, 0.92, Vec3::new(0.5, 0.1, 0.18), mul(c.palette.lamp, 1.1));
    }
}
