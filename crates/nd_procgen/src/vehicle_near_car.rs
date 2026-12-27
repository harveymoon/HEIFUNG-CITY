//! [r45-cars] The near car: hatchback, sedan, coupe, SUV and pickup, drawn
//! as coachwork ([`super::skin`]) on their shape ([`super::form`]).
//!
//! Every panel is its own outline on the solid: bumpers, fenders, doors,
//! hood, trunk lid, roof, pillars, with the lamps, grilles, windows and
//! wheel arches cut out of them. Close up ([`NearDetail::Close`]) the cuts
//! are real gaps with rolled edges, the lamps are bowls with their lenses
//! under a clear cover and the windows are clear over a cabin; in the middle
//! distance the same outlines are drawn on a coarser grid, the gaps as
//! lines, the lamps and windows as plain faces.
//!
//! The fronts and backs are in [`super::face`], the wheels in
//! [`super::rims`], what is behind the glass in [`super::cabin`].

use super::face::{cover, rail, Front, Tail};
use super::form::{Form, Guide};
use super::near::*;
use super::skin::*;
use super::*;

/// What every part of the car is drawn with.
pub(super) struct Kit<'a> {
    pub f: &'a Form,
    pub close: bool,
    /// The cut edges of panels.
    pub hem: Option<Hem>,
    /// Longest edge of an outline.
    pub seg: f32,
    pub g: Guide,
    /// The variant's number, for choices among designs.
    pub look: u64,
    /// The unrolled view of the lower body, its top, the greenhouse from the
    /// side and from above, the windshield and the back glass.
    pub wrap: Sheet<'a>,
    pub top: Sheet<'a>,
    side: Sheet<'a>,
    pub roof: Sheet<'a>,
    screen: Sheet<'a>,
    back: Sheet<'a>,
    /// Where the lower body's side turns into its top, by `a`.
    pub brow: Vec<(f32, Vec3)>,
    pub house: House,
    /// The right half: body, lamps' glow, clear parts (mirrored at the end).
    pub body: MeshData,
    pub lights: MeshData,
    pub glass: MeshData,
    /// What there is only one of.
    pub whole: MeshData,
}

/// A smooth interpolation in a table of `(a, point)`.
fn along(t: &[(f32, Vec3)], a: f32) -> Vec3 {
    let i = t.partition_point(|v| v.0 < a).clamp(1, t.len() - 1);
    let (p, q) = (t[i - 1], t[i]);
    p.1.lerp(q.1, ((a - p.0) / (q.0 - p.0)).clamp(0.0, 1.0))
}

/// Rows of the unrolled view.
const ROWS: usize = 13;

impl Kit<'_> {
    /// The brow at `a`: the side's panels end here, a hair past where the
    /// top's begin ([`Kit::brow_in`]), so no light shows between them.
    pub fn brow(&self, a: f32) -> Vec3 {
        along(&self.brow, a) + Vec3::Y * 0.0015
    }

    /// The brow over the place `a`, moved `inward` over the top, as a point
    /// of the top view.
    fn brow_in(&self, a: f32, inward: f32) -> Vec2 {
        let p = along(&self.brow, a);
        let (_, d) = self.g.ray(Vec2::new(a, 0.5));
        Vec2::new(p.x + d.x * inward, p.z + d.z * inward)
    }

    /// A sheet-metal panel of the lower body in the unrolled view.
    #[track_caller]
    fn wrap_panel(&mut self, out: &[Pt], c: [f32; 4]) {
        self.wrap.panel(&mut self.body, out, c, 0.0, self.hem, false);
    }
}

/// The unrolled view's grid: columns closer together around the corners, and
/// rows that follow the sill, the creases and the brow.
fn wrap_sheet<'a>(f: &'a Form, skin: &'a Skin<'a>, step: f32) -> (Sheet<'a>, Vec<(f32, Vec3)>) {
    let g = f.guide();
    let end = g.end();
    let fine = Sheet::new(skin, move |q| g.ray(q), vec![], vec![]);
    // The brow: up each column until the body faces as much up as out.
    let na = if step < 0.15 { 84 } else { 44 };
    let brow: Vec<(f32, Vec3)> = (0..=na)
        .map(|i| {
            let a = end * i as f32 / na as f32;
            let x = g.ray(Vec2::new(a, 0.0)).0.x.clamp(f.d.rx, f.d.fx);
            let top = f.top.at(x.min(f.d.fx - 0.05));
            let (mut lo, mut hi) = (top - 0.22, top + 0.04);
            for _ in 0..11 {
                let y = (lo + hi) * 0.5;
                if fine.at(Vec2::new(a, y)).1.y < 0.70 { lo = y } else { hi = y }
            }
            (a, fine.at(Vec2::new(a, lo)).0)
        })
        .collect();
    let table: Vec<[f32; ROWS]> = brow
        .iter()
        .map(|&(a, b)| {
            let x = g.ray(Vec2::new(a, 0.0)).0.x.clamp(f.d.rx, f.d.fx);
            let lo = f.sill.at(x);
            let (ll, cr) = (f.low_line.at(x), f.crease.at(x));
            let hi = b.y;
            let mut r = [lo + 0.012, lo + 0.055, ll - 0.002, ll + 0.045, lerp(ll, cr, 0.42), lerp(ll, cr, 0.70), cr - 0.035, cr, cr + 0.03, lerp(cr, hi, 0.45), hi - 0.045, hi - 0.020, hi - 0.004];
            for k in (0..ROWS).rev() {
                let cap = if k + 1 < ROWS { r[k + 1] - 0.004 } else { hi };
                r[k] = r[k].min(cap);
            }
            r
        })
        .collect();
    let table = std::rc::Rc::new((brow.iter().map(|b| b.0).collect::<Vec<f32>>(), table));
    let keep: Vec<usize> = if step < 0.15 { (0..ROWS).collect() } else { vec![2, 4, 7, 10] };
    let rows: Vec<Box<dyn Fn(f32) -> f32 + 'a>> = keep
        .into_iter()
        .map(|k| {
            let t = table.clone();
            Box::new(move |a: f32| {
                let i = t.0.partition_point(|v| *v < a).clamp(1, t.0.len() - 1);
                let u = ((a - t.0[i - 1]) / (t.0[i] - t.0[i - 1])).clamp(0.0, 1.0);
                lerp(t.1[i - 1][k], t.1[i][k], u)
            }) as Box<dyn Fn(f32) -> f32 + 'a>
        })
        .collect();
    let (c0, c1) = (g.w - g.r, g.along(f.d.fx - g.r));
    let (c2, c3) = (g.along(f.d.rx + g.r), g.end() - (g.w - g.r));
    let mut cols = lines(0.0, c0, step);
    cols.extend(lines(c0, c1, step * 0.55));
    cols.extend(lines(c1, c2, step));
    cols.extend(lines(c2, c3, step * 0.55));
    cols.extend(lines(c3, end, step));
    (Sheet::new(skin, move |q| g.ray(q), cols, rows), brow)
}

/// The near car, on the same dimensions as the far one ([`CarDims`]).
pub(super) fn car(b: &mut B, col: [f32; 3], d: NearDetail) {
    let m = *b.m;
    let f = Form::of(&m);
    let CarDims { fx, rx, hw, tall, cab_f, roof_f, cab_r, roof_r, r, ww, ax_f, ax_r, .. } = f.d;
    let close = d.close();
    let step = d.cell();
    let (low, green) = (|p: Vec3| f.low(p), |p: Vec3| f.green(p));
    let (lower, upper) = (Skin { d: &low }, Skin { d: &green });
    let (wrap, brow) = wrap_sheet(&f, &lower, step);
    let house = House::of(&f, &m, close);
    // Rows of the views from above: flat ones over the middle, some along
    // the fold in the hood, and some along the edge where the metal turns
    // down; each keeps inside the next.
    let (gd, bz) = (f.guide(), brow.clone());
    let brow_z = std::rc::Rc::new(move |x: f32| along(&bz, gd.along(x)).z);
    let top_rows: Vec<Row> = {
        let (flat, fold, edge): (&[f32], &[f32], &[f32]) = if close { (&[0.16, 0.32], &[0.0, 0.25, 0.5, 0.75, 1.0], &[0.16, 0.075, 0.030, 0.006]) } else { (&[0.28], &[0.0, 0.5, 1.0], &[0.12]) };
        let fr = &f;
        let inner = flat.len() + fold.len();
        (0..inner + edge.len())
            .map(|i| {
                let bz = brow_z.clone();
                Box::new(move |x: f32| {
                    let brow = bz(x);
                    match i.checked_sub(flat.len()) {
                        None => hw * flat[i],
                        Some(k) if k < fold.len() => fr.fold(x, fold[k]).min(brow - edge[0] - 0.008 * (inner - i) as f32),
                        Some(k) => brow - edge[k - fold.len()],
                    }
                }) as Row
            })
            .collect()
    };
    let gz = std::rc::Rc::new(house.gut.clone());
    let roof_rows: Vec<Row> = (if close { vec![0.22f32, 0.44, 0.64, 0.80, 0.91, 0.975] } else { vec![0.45, 0.85] })
        .into_iter()
        .map(|t| {
            let g = gz.clone();
            Box::new(move |x: f32| line_z(&g, x) * t) as Row
        })
        .collect();
    let mut tx = lines(rx, cab_r, step);
    tx.extend(lines(cab_f - 0.1, fx - 0.4, step));
    tx.extend(lines(fx - 0.4, fx, step * 0.6));
    let top = Sheet::top(&lower, 1.7, tx, top_rows);
    let gy = |t: f32| move |f: &Form, x: f32| lerp(f.belt.at(x), f.gutter(x).y, t);
    let fr = &f;
    let side_rows: Vec<Box<dyn Fn(f32) -> f32 + '_>> = (if close { vec![0.2f32, 0.4, 0.6, 0.78, 0.9, 0.97] } else { vec![0.5, 0.9] }).into_iter().map(|t| Box::new(move |x: f32| gy(t)(fr, x.clamp(roof_r, roof_f))) as Box<dyn Fn(f32) -> f32 + '_>).collect();
    let side = Sheet::side(&upper, 1.3, lines(cab_r - 0.1, cab_f + 0.1, step), side_rows);
    let roof = Sheet::top(&upper, 2.6, lines(roof_r - 0.3, roof_f + 0.3, step), roof_rows);
    let slope = |at: Vec3, ang: f32, dir: f32| {
        let (u, n) = (Vec3::new(-dir * ang.cos(), ang.sin(), 0.0), Vec3::new(dir * ang.sin(), ang.cos(), 0.0));
        move |q: Vec2| (at + u * q.y + Vec3::Z * q.x + n * 0.4, -n)
    };
    let (fo, ro) = (Vec3::new(cab_f, f.cowl, 0.0), Vec3::new(cab_r, f.back_y(), 0.0));
    let across = lines(0.0, hw, if close { 0.11 } else { 0.4 });
    let screen = Sheet::new(&upper, slope(fo, f.rake_f, 1.0), across.clone(), flat_rows(lines(-0.1, 1.4, if close { 0.14 } else { 0.5 })));
    let back = Sheet::new(&upper, slope(ro, f.rake_r, -1.0), across, flat_rows(lines(-0.1, 1.4, if close { 0.14 } else { 0.5 })));
    let mut k = Kit { f: &f, close, hem: Some(if close { Hem::CUT } else { Hem::Line(0.009) }), seg: if close { 0.075 } else { 0.3 }, g: f.guide(), look: look_hash(&m), wrap, top, side, roof, screen, back, brow, house, body: MeshData::default(), lights: MeshData::default(), glass: MeshData::default(), whole: MeshData::default() };

    let paint = part(col, kind::PAINT, 1.0);
    let black = part(TRIM, kind::TRIM, 1.0);
    // The doors of a black-and-white.
    let police = m.livery == Livery::Police;
    let leaf = if police { part(super::service::WHITE, kind::PAINT, 1.0) } else { paint };
    let cheap = m.class == VehicleClass::Cheap;
    // ── the lines the sides are cut along ──
    let ra = f.arch;
    let cy = r + 0.012;
    let g = k.g;
    let sill = |x: f32| f.sill.at(x);
    let rocker = |x: f32| f.rocker(x);
    let doors = Doors::of(&f, &m);
    let Doors { fd, bp, rd, two } = doors;
    // The arch over an axle from its front foot to its rear one, between
    // the heights it is cut at.
    let arch = |ax: f32, y0: f32, y1: f32| -> Vec<Vec2> {
        let a0 = ((y0 - cy) / ra).clamp(-0.99, 0.99).asin();
        let a1 = std::f32::consts::PI - ((y1 - cy) / ra).clamp(-0.99, 0.99).asin();
        let n = if close { 18 } else { 7 };
        (0..=n).map(|i| lerp(a0, a1, i as f32 / n as f32)).map(|t| Vec2::new(ax + ra * t.cos(), cy + ra * t.sin())).collect()
    };
    let side_pt = |p: Vec2| pt(g.along(p.x), p.y);
    let door_front = |y: f32| doors.front(&f, y);
    let brow_y = |k: &Kit, x: f32| k.brow(g.along(x)).y;
    let on_arch = |ax: f32, y: f32, s: f32| Vec2::new(ax + s * (ra * ra - (y - cy).powi(2)).max(0.0).sqrt(), y);

    // ── front bumper ──
    let front = Front::of(&k, &m);
    let foot = sill(fx - 0.4);
    let cut = front.cut;
    let ahead: Vec<Vec2> = {
        let a = arch(ax_f, foot, foot);
        let mut v: Vec<Vec2> = a.into_iter().filter(|v| v.x > ax_f && v.y < cut - 0.01).collect();
        v.push(on_arch(ax_f, cut, 1.0));
        v
    };
    front.draw(&mut k, paint, foot, &ahead);
    // ── fender ──
    {
        let y0 = rocker(fd);
        let mut p = vec![pt(g.along(door_front(y0)), y0)];
        p.extend(arch(ax_f, foot, y0).iter().rev().filter(|v| v.x < ax_f || v.y > cut + 0.01).map(|&v| side_pt(v)));
        p.push(side_pt(on_arch(ax_f, cut, 1.0)));
        // Along the bumper's cut to the lamp, up its outer end, and back
        // along the brow to the door.
        let l = &front.lamp;
        p.push(pt(l.low[0].x, l.low[0].y));
        p.extend(l.outer.iter().rev().map(|q| pt(q.x, q.y)));
        let e = l.top[l.top.len() - 1];
        p.push(open(e.x, e.y));
        let a1 = g.along(door_front(f.belt.at(fd)));
        for i in 1..12 {
            let a = lerp(e.x, a1, i as f32 / 12.0);
            p.push(open(a, k.brow(a).y));
        }
        p.push(pt(a1, k.brow(a1).y));
        for i in 1..5 {
            let y = lerp(k.brow(a1).y, y0, i as f32 / 5.0);
            p.push(pt(g.along(door_front(y)), y));
        }
        let out = dense(&p, k.seg);
        k.wrap_panel(&out, paint);
    }
    // ── doors ──
    let odd = b.detail && cheap && m.wear >= 1;
    let odd_col = if odd {
        let c = if b.rng.random_bool(0.5) { PRIMER } else { let n = b.pal.vehicle_paint.len().max(1); mul(at(&b.pal.vehicle_paint, b.rng.random_range(0..n)), 0.85) };
        Some(part(c, if c == PRIMER { kind::ROUGH } else { kind::PAINT }, 1.0))
    } else {
        None
    };
    let mut odd_side = MeshData::default();
    // Whether the doors are in the body's own paint, on the left and right.
    let mut own = [!police; 2];
    let bl = |y: f32| doors.mid(&f, y);
    {
        let mut p = vec![pt(g.along(bl(rocker(bp))), rocker(bp)), pt(g.along(door_front(rocker(fd))), rocker(fd))];
        for i in 1..5 {
            let y = lerp(rocker(fd), brow_y(&k, fd), i as f32 / 5.0);
            p.push(pt(g.along(door_front(y)), y));
        }
        for i in 0..=8 {
            let x = lerp(fd, bp, i as f32 / 8.0);
            p.push(Pt { q: Vec2::new(g.along(x), brow_y(&k, x)), hem: i == 8 });
        }
        let out = dense(&p, k.seg);
        if let Some(c) = odd_col {
            let mut one = MeshData::default();
            k.wrap.panel(&mut one, &out, c, 0.0, k.hem, false);
            let mut first = MeshData::default();
            k.wrap.panel(&mut first, &out, leaf, 0.0, k.hem, false);
            // The odd door on one side, its first one on the other.
            let right = b.rng.random_bool(0.5);
            let (r, l) = if right { (&one, &first) } else { (&first, &one) };
            odd_side.append(r);
            mirrored(&mut odd_side, l);
            own[right as usize] = false;
        } else {
            k.wrap_panel(&out, leaf);
        }
    }
    let rear_edge = |y: f32| doors.back(&f, y);
    if !two {
        let y0 = rocker(rd + 0.3);
        let mut p = vec![pt(g.along(rear_edge(y0)), y0), pt(g.along(bl(rocker(bp))), rocker(bp))];
        for i in 1..3 {
            let y = lerp(rocker(bp), brow_y(&k, bp), i as f32 / 3.0);
            p.push(pt(g.along(bl(y)), y));
        }
        for i in 0..=8 {
            let x = lerp(bp, rd, i as f32 / 8.0);
            p.push(Pt { q: Vec2::new(g.along(x), brow_y(&k, x)), hem: i == 8 });
        }
        let n = if close { 14 } else { 6 };
        for i in 1..n {
            let y = lerp(brow_y(&k, rd), y0, i as f32 / n as f32);
            p.push(pt(g.along(rear_edge(y)), y));
        }
        let out = dense(&p, k.seg);
        k.wrap_panel(&out, leaf);
    }
    // ── rockers ──
    {
        let (x0, x1) = (ax_r + ra * 0.985, ax_f - ra * 0.985);
        let p = [pt(g.along(x0), sill(x0)), pt(g.along(x1), sill(x1)), pt(g.along(x1), rocker(x1)), pt(g.along(x0), rocker(x0))];
        let out = dense(&p, k.seg);
        k.wrap_panel(&out, if tall || cheap { black } else { paint });
    }
    // ── quarter panel ──
    let tail = Tail::of(&k, &m);
    let (tfoot, tcut) = (sill(rx + 0.3), tail.cut);
    let mut flap = None;
    {
        let y0 = if two { rocker(bp) } else { rocker(rd + 0.3) };
        let mut p = vec![pt(g.along(rear_edge(y0)), y0)];
        p.extend(arch(ax_r, y0, tcut).iter().filter(|v| v.x > ax_r || v.y > tcut + 0.01).map(|&v| side_pt(v)));
        p.push(side_pt(on_arch(ax_r, tcut, -1.0)));
        // Along the bumper's cut to the lamp, up its front end, and forward
        // along the brow.
        let l = &tail.lamp;
        p.push(pt(l.low[0].x, l.low[0].y));
        p.extend(l.outer.iter().rev().map(|q| pt(q.x, q.y)));
        let e = l.top[l.top.len() - 1];
        p.push(pt(e.x, e.y));
        p.push(open(e.x, k.brow(e.x).y));
        let a1 = g.along(if two { bl(0.8) } else { rd });
        for i in 1..12 {
            let a = lerp(e.x, a1, i as f32 / 12.0);
            p.push(open(a, k.brow(a).y));
        }
        p.push(pt(a1, k.brow(a1).y));
        let n = if two { 4 } else if close { 14 } else { 6 };
        for i in 1..n {
            let y = lerp(k.brow(a1).y, y0, i as f32 / n as f32);
            p.push(pt(g.along(rear_edge(y)), y));
        }
        // The fuel flap on the right side.
        let qx = ax_r - 0.03;
        let (lo, hi) = (cy + ra + 0.035, k.brow(g.along(qx)).y - 0.045);
        let (qy, room) = ((lo + hi) * 0.5, hi - lo);
        if close && !pickup_bed(&m) && room > 0.10 {
            let (w, h) = (0.075, (room * 0.46).min(0.070));
            let ring = rounded(&[pt(g.along(qx - w), qy - h), pt(g.along(qx + w), qy - h), pt(g.along(qx + w), qy + h), pt(g.along(qx - w), qy + h)], &[if k.look % 2 == 0 { 0.028 } else { 0.060 }]);
            flap = Some((dense(&p, k.seg), ring));
        }
        if let Some((out, ring)) = &flap {
            for part in carve(out, std::slice::from_ref(ring)) {
                k.wrap.panel(&mut odd_side, &dense(&part, k.seg), paint, 0.0, k.hem, false);
            }
            k.wrap.panel(&mut odd_side, &dense(ring, k.seg), paint, 0.0, k.hem, false);
            let mut left = MeshData::default();
            k.wrap.panel(&mut left, out, paint, 0.0, k.hem, false);
            mirrored(&mut odd_side, &left);
        } else {
            let out = dense(&p, k.seg);
            k.wrap_panel(&out, paint);
        }
    }
    // ── the back ──
    let behind: Vec<Vec2> = {
        let mut v = vec![on_arch(ax_r, tcut, -1.0)];
        v.extend(arch(ax_r, tfoot, tfoot).into_iter().filter(|v| v.x < ax_r && v.y < tcut - 0.01));
        v
    };
    tail.draw(&mut k, paint, tfoot, &behind);
    // ── the lower body's top: hood, cowl, trunk lid ──
    tops(&mut k, &m, doors, paint, black);
    greenhouse(&mut k, &m, col, doors);
    // ── under and inside the arches ──
    for ax in [ax_f, ax_r] {
        well(&mut k, ax, ra, cy);
    }
    underside(&mut k);
    fittings(&mut k, &m, col, doors);
    super::kit::dress(b, &mut k, doors, col);
    // Where the bumpers end: at the arch, and at the lamp's outer corner.
    let cut = |ax: f32, y: f32, s: f32, lamp: Vec2| [on_arch(ax, y, s), Vec2::new(g.along(0.0) - lamp.x, lamp.y)];
    let cuts = [cut(ax_f, front.cut, 1.0, front.lamp.low[0]), cut(ax_r, tail.cut, -1.0, tail.lamp.low[0])];
    if police {
        super::service::police_marks(b, &mut k, doors);
    }

    let [body, lights, glass, whole] = [&mut k.body, &mut k.lights, &mut k.glass, &mut k.whole].map(std::mem::take);
    both(&mut b.body, &body);
    b.body.append(&odd_side);
    b.body.append(&whole);
    super::kit::rust(b, &k, doors, cuts, own, col);
    both(&mut b.lights, &lights);
    both(&mut b.glass, &glass);
    if close {
        let from = b.body.positions.len();
        super::cabin::car(b, &f, doors, (Vec2::new(ax_r, cy), ra));
        clear_wells(&mut b.body, from, &[ax_f, ax_r].map(|ax| (Vec2::new(ax, cy), ra)), hw - WELL);
        b.seats = super::cabin::seats(&f, &m, doors);
    }
    weld(&mut b.body);
    weld(&mut b.glass);
    // ── wheels ──
    let tire = if m.tuned { ww.min(0.29) } else { ww };
    for ax in [ax_f, ax_r] {
        // Just inside the arch's edge.
        let z = f.half(ax, cy + ra + 0.01) - 0.012;
        super::rims::axle(b, d, ax, r, z, tire);
    }
    let x = lerp(roof_r, roof_f, 0.55);
    b.roof = Some((x, f.roof_y(x, 0.0), f.gutter(x).z - 0.10));
    b.form = Some(f.clone());
}

/// Whether the car carries a bed instead of a trunk.
fn pickup_bed(m: &VehicleModel) -> bool {
    m.body == BodyType::Pickup
}

/// A patch laid on both sides of a car over `x` by `y` of the side view,
/// `lift` off it: stripes, livery bands.
pub(super) fn side_rect(m: &mut MeshData, f: &Form, x: (f32, f32), y: (f32, f32), lift: f32, c: [f32; 4]) {
    let low = |p: Vec3| f.low(p).min(f.green(p));
    let skin = Skin { d: &low };
    let sheet = Sheet::side(&skin, 1.4, lines(x.0, x.1, 0.3), flat_rows(lines(y.0, y.1, 0.14)));
    let mut one = MeshData::default();
    sheet.panel(&mut one, &dense(&[open(x.0, y.0), open(x.1, y.0), open(x.1, y.1), open(x.0, y.1)], 0.3), c, lift, None, false);
    both(m, &one);
}

/// 1 at `lo`, 0 at `hi`, eased.
fn step_down(y: f32, lo: f32, hi: f32) -> f32 {
    1.0 - step(lo, hi, y)
}

/// Whether a car has two doors rather than four.
fn two_doors(m: &VehicleModel) -> bool {
    matches!(m.body, BodyType::Coupe | BodyType::Pickup) || m.body == BodyType::Hatchback && m.class == VehicleClass::Cheap
}

/// Where the doors are cut: the front door's front edge, its back edge, the
/// rear door's back edge at the sill; two doors only.
#[derive(Clone, Copy)]
pub(super) struct Doors {
    pub fd: f32,
    pub bp: f32,
    pub rd: f32,
    pub two: bool,
}

impl Doors {
    fn of(f: &Form, m: &VehicleModel) -> Doors {
        let CarDims { tall, cab_f, cab_r, ax_r, .. } = f.d;
        let two = two_doors(m);
        let fd = cab_f - 0.10;
        let bp = if two { (fd - 1.30).max(ax_r + f.arch + 0.10) } else { fd - 0.98 - if tall { 0.05 } else { 0.0 } };
        let rd = if pickup_bed(m) { cab_r + 0.03 } else { (ax_r + 0.18).max(bp - 1.05) };
        Doors { fd, bp, rd, two }
    }

    /// The front door's front edge at height `y`.
    pub fn front(&self, f: &Form, y: f32) -> f32 {
        self.fd + 0.03 * step_down(y, f.rocker(self.fd), f.belt.at(self.fd))
    }

    /// The cut behind the front door.
    pub fn mid(&self, f: &Form, y: f32) -> f32 {
        self.bp + 0.012 * step_down(y, f.rocker(self.bp), f.belt.at(self.bp))
    }

    /// Where the quarter panel begins: behind the only door, or behind the
    /// rear one, whose edge comes down from the pillar and around the arch.
    pub fn back(&self, f: &Form, y: f32) -> f32 {
        if self.two {
            return self.mid(f, y);
        }
        let (r, dy) = (f.arch + 0.075, y - f.d.r - 0.012);
        let bend = if dy.abs() < r { f.d.ax_r + (r * r - dy * dy).sqrt() } else { f32::MIN };
        bend.max(self.rd)
    }
}

/// The hood, the strip of fender beside it, the cowl, the trunk lid.
fn tops(k: &mut Kit, m: &VehicleModel, doors: Doors, paint: [f32; 4], black: [f32; 4]) {
    let f = k.f;
    let CarDims { rx, hw, cab_f, cab_r, .. } = f.d;
    let g = k.g;
    let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
    let gap_in = 0.030;
    // The hood's rear edge lies in front of the windshield's foot.
    let rear = |z: f32| f.screen_x(f.cowl, z) + 0.085;
    let a_end = g.along(cab_f - 0.02);
    // Along the nose and the fender, a little in from the brow. (A strip
    // beside the hood or the lid runs a little over the side's edge: around
    // a corner their two outlines bow apart. Not where the side falls
    // straight from the brow: seen from above, the next metal lies far down
    // the flank there, before the wheel.)
    const LAP: f32 = -0.006;
    let lapped = |k: &Kit, a: f32, by: f32| {
        let over = [a - by, a, a + by].iter().all(|&a| k.top.at(k.brow_in(a, LAP * 1.5)).0.y > k.brow(a).y - 0.03);
        k.brow_in(a, if over { LAP } else { 0.0 })
    };
    let n = if k.close { 34 } else { 14 };
    let side_from = hw * 0.62;
    let cut_in = |a: f32| gap_in * step(side_from - 0.1, side_from + 0.12, a);
    let cut: Vec<Vec2> = (0..=n).map(|i| lerp(0.0, a_end, i as f32 / n as f32)).map(|a| k.brow_in(a, cut_in(a))).collect();
    let mut p: Vec<Pt> = Vec::new();
    for q in cut.iter().filter(|q| q.x > rear(q.y)) {
        p.push(pt(q.x, q.y));
    }
    let zc = p.last().map_or(0.7, |q| q.q.y);
    for i in (0..=6).rev() {
        let z = zc * i as f32 / 6.0;
        p.push(pt(rear(z), z));
    }
    // (The last corner, on the middle line, runs back to the nose.)
    let l = p.len();
    p[l - 1].hem = false;
    let out = dense(&p, k.seg);
    k.top.panel(&mut k.body, &out, paint, 0.0, k.hem, false);
    // The strip of the fender's top beside it. Past the hood's corner its
    // inner edge bends in to the pillar's foot; behind the gap the door's
    // top runs on under the window.
    // (Where the pillar comes out of the metal.)
    let foot = (0..4).fold(f.a_post(f.belt.at(cab_f - 0.1)), |p, _| f.a_post(f.deck(p.x, p.z))).x.min(rear(zc) - 0.05);
    let inner = |a: f32| {
        let b = along(&k.brow, a);
        let under = (b.z - f.glass_half(b.x, f.belt.at(b.x)) + 0.03).max(gap_in);
        k.brow_in(a, lerp(cut_in(a), under, step(rear(zc), foot, b.x)))
    };
    let a_fd = g.along(doors.fd);
    let first = (0..=n).map(|i| lerp(0.0, a_end, i as f32 / n as f32)).find(|&a| cut_in(a) > 0.002).unwrap_or(0.0);
    let ns = if k.close { 30 } else { 13 };
    let strips = [(first, a_fd, ns), (a_fd, g.along(k.house.x0 - 0.06), 4)].map(|(a, b, m)| {
        let at = |i: usize| lerp(a, b, i as f32 / m as f32);
        let mut p: Vec<Pt> = (0..=m).map(|i| lapped(k, at(i), (b - a) / m as f32)).map(|q| open(q.x, q.y)).collect();
        p[m].hem = b == a_fd;
        p.extend((0..=m).rev().map(|i| inner(at(i))).map(|q| pt(q.x, q.y)));
        let l = p.len();
        p[l - 1].hem = a == a_fd;
        p
    });
    for p in &strips {
        k.top.panel(&mut k.body, p, paint, 0.0, k.hem, false);
    }
    // The cowl: black, from the hood's edge in under the windshield, and on
    // back under the side glass as the sill's top.
    let mut p = Vec::new();
    for i in 0..=6 {
        let z = zc * i as f32 / 6.0;
        p.push(open(rear(z) + 0.004, z));
    }
    // (On under the end of the fender's strip.)
    let zo = k.brow_in(a_end, 0.004).y;
    let xo = (cab_f - 0.02).max(rear(zc)) + 0.02;
    p.push(open(xo, zc));
    p.push(open(xo, zo));
    let x1 = (k.house.x0 - 0.04).max(cab_f - 0.48);
    p.push(open(x1, zo));
    p.extend([x1, cab_f - 0.5].map(|x| open(x, f.glass_half(x, f.belt.at(x)) - 0.03)));
    p.push(open(cab_f - 0.5, 0.0));
    k.top.panel(&mut k.body, &p, black, -0.004, None, false);
    // The sills under the side windows, and behind the back glass.
    let xs = |x: f32| k.brow(g.along(x));
    let back_end = if trunk {
        cab_r - 0.1
    } else if pickup_bed(m) {
        cab_r - 0.03
    } else {
        rx + 0.10
    };
    // (The shoulder rises to the foot of the glass, and falls again behind
    // the last window and before the first. It begins behind the door's gap.)
    let (w1, w0, front) = (k.house.x0, k.house.xe, doors.fd - 0.010);
    let ledge: Vec<[(Vec3, Vec3); 2]> = lines(front, back_end, k.seg * 2.0)
        .into_iter()
        .map(|x| {
            let a = xs(x);
            let up = step(back_end, w0 - 0.02, x) * step(front, w1 - 0.02, x);
            let y = lerp(a.y - 0.001, f.belt.at(x) + 0.006, up);
            let c = Vec3::new(a.x, y, lerp(f.glass_half(x, f.belt.at(x)) - 0.015, k.side.at(Vec2::new(x, y)).0.z - 0.003, up));
            let n = Vec3::new(0.0, a.z - c.z, c.y - a.y).normalize_or(Vec3::Y);
            [(a, (n + Vec3::Z * 0.45).normalize()), (c, n)]
        })
        .collect();
    for w in ledge.windows(2) {
        strip4(&mut k.body, [w[0][0], w[1][0], w[1][1], w[0][1]], paint);
    }
    if !trunk && !pickup_bed(m) {
        // The tailgate's shelf under its glass, and on around the corner.
        let n = if k.close { 18 } else { 7 };
        let (a0, a1) = (g.along(rx + 0.34), g.end());
        let line: Vec<(Vec3, Vec3)> = (0..=n)
            .map(|i| k.brow(lerp(a0, a1, i as f32 / n as f32)))
            .map(|p| {
                let z = (p.z - 0.03).min(f.glass_half(p.x.max(cab_r + 0.05), p.y) - 0.020).max(0.0);
                (p, Vec3::new((f.back_x(p.y, z) + 0.020).max(p.x), p.y - 0.003, z))
            })
            .collect();
        let up = Vec3::new(-0.15, 1.0, 0.1).normalize();
        for w in line.windows(2) {
            strip4(&mut k.body, [(w[0].0, up), (w[1].0, up), (w[1].1, up), (w[0].1, up)], paint);
        }
    }
    if trunk {
        // The lid ends in front of the glass, the gap between them black.
        let foot = |z: f32| f.back_foot(z) - 0.010;
        let (a0, a1) = (g.along(cab_r + 0.12), g.end());
        let n = if k.close { 26 } else { 10 };
        let cut_in = |a: f32| 0.045 * step(g.rear(hw * 0.62), g.rear(hw * 0.62) - 0.2, a);
        let line: Vec<Vec2> = (0..=n).map(|i| lerp(a0, a1, i as f32 / n as f32)).map(|a| k.brow_in(a, cut_in(a))).collect();
        let ahead = |q: Vec2| q.x - foot(q.y);
        let from = (0..n).find(|&i| ahead(line[i]) <= 0.0).unwrap_or(0);
        let corner = if from == 0 {
            line[0]
        } else {
            let (u, v) = (line[from - 1], line[from]);
            u.lerp(v, ahead(u) / (ahead(u) - ahead(v)).max(1e-5))
        };
        let mut p: Vec<Pt> = vec![Pt { q: corner, hem: true }];
        for i in from..=n {
            let a = lerp(a0, a1, i as f32 / n as f32);
            // The lid's back edge folds down into its face.
            p.push(Pt { q: line[i], hem: cut_in(a) > 0.002 });
        }
        let z0 = corner.y;
        for i in 0..8 {
            let z = z0 * i as f32 / 8.0;
            p.push(pt(foot(z), z));
        }
        k.top.panel(&mut k.body, &p, paint, 0.0, k.hem, false);
        // The quarter panel's top beside it.
        let mut p: Vec<Pt> = Vec::new();
        let i1 = (0..=n).rev().find(|&i| cut_in(lerp(a0, a1, i as f32 / n as f32)) > 0.002).unwrap_or(n);
        for i in 0..=i1 {
            let q = lapped(k, lerp(a0, a1, i as f32 / n as f32), (a1 - a0) / n as f32);
            p.push(open(q.x, q.y));
        }
        for i in (0..=i1).rev() {
            let q = line[i];
            p.push(pt(q.x, q.y));
        }
        let l = p.len();
        p[l - 1].hem = false;
        k.top.panel(&mut k.body, &p, paint, 0.0, k.hem, false);
        // The shelf the back glass stands on, from under the lid to under
        // the pillars.
        let mut p = vec![open(cab_r + 0.4, 0.0)];
        for i in 0..=6 {
            let z = z0 * i as f32 / 6.0;
            p.push(open(foot(z) - 0.030, z));
        }
        for i in 0..=5 {
            let x = lerp(foot(z0), cab_r + 0.4, i as f32 / 5.0);
            p.push(open(x, (f.glass_half(x, f.belt.at(x)) - 0.012).max(z0)));
        }
        k.top.panel(&mut k.body, &dense(&p, k.seg * 2.0), black, -0.006, None, false);
    }
}

/// How far from the middle a line along the car runs at `x` (its points
/// from front to back).
fn line_z(g: &[Vec3], x: f32) -> f32 {
    let i = g.partition_point(|p| p.x > x).clamp(1, g.len() - 1);
    let (a, b) = (g[i - 1], g[i]);
    lerp(a.z, b.z, ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0))
}

/// The lines of the greenhouse, all on its solid: where its faces meet (the
/// panels on both sides of a line are cut along the same points), and the
/// window opening in its side.
pub(super) struct House {
    /// Up the windshield pillar, back along the gutter, down the rear pillar.
    ap: Vec<Vec3>,
    gut: Vec<Vec3>,
    cp: Vec<Vec3>,
    /// Over the windshield and over the back glass, from the middle out to
    /// the pillar's top.
    hf: Vec<Vec3>,
    hr: Vec<Vec3>,
    /// The opening's outline, its front and back lower corners, the ends of
    /// its upper edge.
    opening: Vec<Pt>,
    x0: f32,
    xe: f32,
    x1: f32,
    x2: f32,
    rail_h: f32,
}

impl House {
    /// The roof's edge over the windshield and over the back glass, on the
    /// middle line.
    pub fn front_top(&self) -> Vec3 {
        self.hf[0]
    }
    pub fn back_top(&self) -> Vec3 {
        self.hr[0]
    }
    fn belt(f: &Form, x: f32) -> f32 {
        f.belt.at(x) + 0.012
    }

    /// The upper edge of the opening.
    fn head(&self, f: &Form, x: f32) -> f32 {
        head_at(f, &self.gut, x, self.rail_h)
    }

    fn of(f: &Form, m: &VehicleModel, close: bool) -> House {
        let CarDims { tall, cab_f, roof_f, cab_r, roof_r, .. } = f.d;
        let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
        let pickup = m.body == BodyType::Pickup;
        let green = |p: Vec3| f.green(p);
        let skin = Skin { d: &green };
        let on = |p: Vec3| {
            let n = skin.normal(p);
            skin.hit(p + n * 0.05, -n)
        };
        // ── the pillars' tops, where three faces meet ──
        // The glass ends this far under the roof's edge.
        let drop = 0.055;
        let (rx_f, rx_r) = (roof_f, roof_r);
        let top = |front: bool| -> Vec3 {
            let mut y = f.gutter(if front { rx_f } else { rx_r }).y - 0.02;
            let mut p = Vec3::ZERO;
            for _ in 0..10 {
                p = if front { f.a_post(y) } else { f.c_post(y) };
                y = f.roof_y(if front { rx_f } else { rx_r }, p.z) - drop;
            }
            on(p)
        };
        let (cf, cr) = (top(true), top(false));
        let na = if close { 10 } else { 4 };
        let at = |i: usize| i as f32 / na as f32;
        let (yb, ybr) = (f.belt.at(cab_f - 0.2) - 0.06, (f.belt.at(cab_r) - 0.05).min(cr.y - 0.1));
        let mut ap: Vec<Vec3> = (0..=na).map(|i| on(f.a_post(lerp(cf.y, yb, at(na - i).powf(1.6))))).collect();
        // (Closer together at the corners, where three panels meet on it.)
        let mut cp: Vec<Vec3> = (0..=na).map(|i| on(f.c_post(lerp(cr.y, ybr, at(i).powf(1.6))))).collect();
        (ap[na], cp[0]) = (cf, cr);
        // The gutter runs out of the one corner and into the other.
        let ng = if close { 34 } else { 8 };
        let (df, dr) = (cf - f.gutter(cf.x), cr - f.gutter(cr.x));
        let mut gut: Vec<Vec3> = (0..=ng)
            .map(|i| {
                // Close together where it bends into the corners.
                let u = i as f32 / ng as f32;
                let x = lerp(cf.x, cr.x, u - 0.8 * (std::f32::consts::TAU * u).sin() / std::f32::consts::TAU);
                on(f.gutter(x) + df * step(cf.x - 0.22, cf.x, x) + dr * step(cr.x + 0.22, cr.x, x))
            })
            .collect();
        (gut[0], gut[ng]) = (cf, cr);
        let over = |front: bool, c: Vec3| -> Vec<Vec3> {
            let nh = if close { 12 } else { 4 };
            let mut v: Vec<Vec3> = (0..=nh)
                .map(|i| {
                    let u = i as f32 / nh as f32;
                    let z = c.z * (1.0 - (1.0 - u) * (1.0 - u));
                    let y = f.roof_y(if front { rx_f } else { rx_r }, z) - drop;
                    on(Vec3::new(if front { f.screen_x(y, z) } else { f.back_x(y, z) }, y, z))
                })
                .collect();
            v[nh] = c;
            v
        };
        let (hf, hr) = (over(true, cf), over(false, cr));
        // ── the window opening ──
        let belt = |x: f32| House::belt(f, x);
        let post_w = 0.075 + if tall { 0.02 } else { 0.0 };
        let rail_h = if tall { 0.075 } else { 0.06 };
        let sail = 0.10;
        let fr_x = |y: f32| f.a_post(y).x - post_w / f.rake_f.sin().max(0.4);
        let head = |x: f32| head_at(f, &gut, x, rail_h);
        let c_w = if trunk { [0.30, 0.17] } else if pickup { [0.09, 0.09] } else { [0.24, 0.20] };
        let yr = cr.y;
        let back_x = |y: f32| {
            let t = ((y - ybr) / (yr - ybr)).clamp(0.0, 1.0);
            f.c_post(y.clamp(ybr, yr)).x + lerp(c_w[0], c_w[1], t)
        };
        let mut o: Vec<Pt> = Vec::new();
        let x0 = fr_x(belt(cab_f - 0.4)) - sail;
        o.push(pt(x0, belt(x0)));
        let n = if close { 8 } else { 3 };
        // Up the windshield pillar to the roof.
        let ytop = head(fr_x(cf.y) - 0.10);
        let mut x1 = x0;
        for i in 1..8 {
            let y = lerp(belt(x0) + 0.05, ytop, i as f32 / 8.0);
            let x = fr_x(y).min(x0 + 0.02);
            if y < head(x) - 0.006 {
                x1 = x - 0.06;
                if close || i % 3 == 1 {
                    o.push(pt(x, y));
                }
            }
        }
        let x2 = back_x(yr - 0.03) + 0.02;
        for i in 0..=n + 2 {
            let x = lerp(x1, x2, i as f32 / (n + 2) as f32);
            o.push(pt(x, head(x)));
        }
        let hb = head(x2);
        for i in 1..n {
            let y = lerp(hb, belt(cab_r), i as f32 / n as f32);
            o.push(pt(back_x(y), y));
        }
        let xe = back_x(belt(cab_r)) + if trunk { 0.05 } else { 0.0 };
        o.push(pt(xe, belt(xe)));
        for i in 1..n {
            let x = lerp(xe, x0, i as f32 / n as f32);
            o.push(pt(x, belt(x)));
        }
        House { ap, gut, cp, hf, hr, opening: rounded(&o, &[0.03]), x0, xe, x1, x2, rail_h }
    }

    /// The pressing around the windows, from the windshield pillar's foot up
    /// and over to the rear pillar's and back along the opening's top, in
    /// three parts: a strip along each pillar's rounded edge, and the rest.
    fn frame(&self, f: &Form) -> Vec<Vec<Pt>> {
        let v2 = |v: &Vec3| Vec2::new(v.x, v.y);
        // Beside a pillar, `w` in from its edge; its top end on the gutter.
        let beside = |line: &[Vec3], w: f32| -> Vec<Vec2> {
            let top = if line[0].y > line[line.len() - 1].y { line[0] } else { line[line.len() - 1] };
            let gx = top.x + w;
            let i = self.gut.partition_point(|p| p.x > gx).clamp(1, self.gut.len() - 1);
            let (a, b) = (self.gut[i - 1], self.gut[i]);
            let on = v2(&a).lerp(v2(&b), ((gx - a.x) / (b.x - a.x)).clamp(0.0, 1.0));
            line.iter().map(|p| if *p == top { on } else { Vec2::new(p.x + w, p.y - (top.y - on.y) * step(top.y - 0.2, top.y, p.y)) }).collect()
        };
        let a_in = beside(&self.ap, -0.050 / f.rake_f.sin().max(0.4));
        let c_in = beside(&self.cp, 0.055 / f.rake_r.sin().max(0.4));
        let strip = |line: &[Vec3], inn: &[Vec2]| -> Vec<Pt> { line.iter().map(v2).chain(inn.iter().rev().copied()).map(|q| open(q.x, q.y)).collect() };
        let (sa, sc) = (strip(&self.ap, &a_in), strip(&self.cp, &c_in));
        let (ga, gc) = (a_in[a_in.len() - 1], c_in[0]);
        let mut p: Vec<Pt> = a_in.iter().copied().chain(self.gut.iter().map(v2).filter(|q| q.x < ga.x - 1e-3 && q.x > gc.x + 1e-3)).chain(c_in.iter().copied()).map(|q| open(q.x, q.y)).collect();
        let lb = f.belt.at(self.xe) - 0.05;
        p.push(open(self.xe, lb));
        // The opening's edge from its back lower corner over the top to
        // the front lower corner.
        let o = &self.opening;
        let nb = o.len();
        let start = (0..nb).max_by(|&i, &j| (o[j].q.x + o[j].q.y * 0.6).total_cmp(&(o[i].q.x + o[i].q.y * 0.6))).unwrap_or(0);
        let mut i = start;
        for _ in 0..nb {
            let q = o[i];
            p.push(Pt { q: q.q, hem: true });
            if (q.q.x - self.x0).abs() < 0.035 && q.q.y < House::belt(f, self.x0) + 0.02 {
                break;
            }
            i = (i + nb - 1) % nb;
        }
        let l = p.len();
        p[l - 1].hem = false;
        p.push(open(self.x0, lb));
        vec![p, sa, sc]
    }

    /// Half the roof seen from above, from the windshield's top to the back
    /// glass's.
    fn roof(&self) -> Vec<Pt> {
        self.hf.iter().chain(&self.gut[1..]).chain(self.hr[..self.hr.len() - 1].iter().rev()).map(|p| open(p.x, p.z)).collect()
    }
}

/// The upper edge of the window opening, under the gutter.
fn head_at(f: &Form, gut: &[Vec3], x: f32, rail_h: f32) -> f32 {
    f.gutter(x.clamp(gut[gut.len() - 1].x, gut[0].x)).y - rail_h
}

/// The outlines of the greenhouse's lining, seen from inside: its frame in
/// the side view, the roof from above; and where the side windows begin and
/// end along their foot.
pub(super) fn linings(f: &Form, m: &VehicleModel) -> (Vec<Vec<Pt>>, Vec<Pt>, (f32, f32)) {
    let h = House::of(f, m, true);
    (h.frame(f).iter().map(|p| dense(p, 0.3)).collect(), dense(&h.roof(), 0.3), (h.xe, h.x0))
}

/// The pillars, the roof, the windows and their frames.
fn greenhouse(k: &mut Kit, m: &VehicleModel, col: [f32; 3], doors: Doors) {
    let f = k.f;
    let CarDims { tall, cab_f, roof_f, cab_r, roof_r, .. } = f.d;
    let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
    let pickup = pickup_bed(m);
    let upscale = m.class == VehicleClass::Expensive;
    let paint = part(col, kind::PAINT, 1.0);
    let gloss = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
    let rubber = part(RUBBER, kind::TRIM, 0.8);
    let h = look_hash(m);
    let two_tone = m.livery == Livery::None && ((m.tuned && h % 3 == 0) || (upscale && h % 4 == 1));
    let roof_c = if m.livery == Livery::Police {
        part(super::service::WHITE, kind::PAINT, 1.0)
    } else if two_tone {
        gloss
    } else {
        paint
    };
    let glass_c = part(GLASS, kind::GLASS, 1.0);
    let house = &k.house;
    let (x0, xe, x1, x2) = (house.x0, house.xe, house.x1, house.x2);
    let belt = |x: f32| House::belt(f, x);
    let head = |x: f32| house.head(f, x);
    let hem = k.close.then_some(Hem::lip(0.004, 0.030, Some(rubber)));
    for p in house.frame(f) {
        k.side.panel(&mut k.body, &dense(&p, k.seg), paint, 0.0, hem, false);
    }
    // ── the panes ──
    // The mirror's sail in the front lower corner is black.
    let split = |x0: f32, x1: f32| -> Vec<Pt> {
        // The opening between two uprights.
        let mut poly: Vec<Vec2> = house.opening.iter().map(|p| p.q).collect();
        if area(&poly) < 0.0 {
            poly.reverse();
        }
        let mut out = Vec::new();
        clip_x(&poly, x0, true, &mut out);
        let p2 = std::mem::take(&mut out);
        clip_x(&p2, x1, false, &mut out);
        out.into_iter().map(|q| pt(q.x, q.y)).collect()
    };
    let (hi, lo) = (x0 + 0.5, xe - 0.6);
    let bw = 0.052;
    let mut panes: Vec<Vec<Pt>> = Vec::new();
    let mut posts: Vec<(f32, f32)> = Vec::new();
    if doors.two || pickup && doors.bp < cab_r + 0.35 {
        panes.push(split(doors.bp + bw * 0.4, hi));
        panes.push(split(lo, doors.bp - bw * 1.2));
        posts.push((doors.bp - bw * 1.2, doors.bp + bw * 0.4));
    } else {
        panes.push(split(doors.bp + bw * 0.3, hi));
        let quarter = doors.rd + 0.05;
        if quarter > xe + 0.16 && !pickup {
            panes.push(split(quarter + 0.018, doors.bp - bw * 1.2));
            panes.push(split(lo, quarter - 0.018));
            posts.push((quarter - 0.018, quarter + 0.018));
        } else {
            panes.push(split(lo, doors.bp - bw * 1.2));
        }
        posts.push((doors.bp - bw * 1.2, doors.bp + bw * 0.3));
    }
    let priv_a = if tall || upscale || m.tuned { 0.72 } else { 0.34 };
    for (i, p) in panes.iter().enumerate() {
        if p.len() < 3 {
            continue;
        }
        let out = dense(p, k.seg);
        if k.close {
            let a = if i == 0 { 0.24 } else { priv_a };
            k.side.panel(&mut k.glass, &out, cover_dark(a), -0.006, None, false);
            k.side.band(&mut k.body, &out, 0.012, rubber, -0.005);
        } else {
            k.side.panel(&mut k.body, &out, glass_c, -0.006, None, false);
        }
    }
    let liner = super::cabin::Trim::of(m).liner;
    for (a, c) in posts {
        // (A hair over the edges of the glass on both sides.)
        let (a, c) = (a - 0.004, c + 0.004);
        let p = split(a, c);
        if p.len() >= 3 {
            let post_c = if m.class == VehicleClass::Cheap && !doors.two { paint } else { gloss };
            k.side.panel(&mut k.body, &dense(&p, k.seg), post_c, -0.003, None, false);
            if k.close {
                // Its trim inside, against the glass.
                k.side.panel(&mut k.body, &dense(&split(a - 0.008, c + 0.008), k.seg * 2.0), liner, -0.012, None, true);
            }
        }
    }
    // The bright (or black) strip along the sill, and over the windows on
    // the expensive ones.
    let strip = if upscale || (m.class == VehicleClass::Mid && h % 2 == 0) { part(CHROME, kind::CHROME, 1.0) } else { rubber };
    let nn = if k.close { 14 } else { 5 };
    let path: Vec<Vec2> = (0..=nn).map(|i| lerp(x0 + 0.02, xe + 0.01, i as f32 / nn as f32)).map(|x| Vec2::new(x, belt(x) - 0.004)).collect();
    rail(&k.side, &mut k.body, &path, 0.020, -0.012, 0.007, strip);
    if upscale && k.close {
        let path: Vec<Vec2> = (0..=nn).map(|i| lerp(x1, x2, i as f32 / nn as f32)).map(|x| Vec2::new(x, head(x) + 0.005)).collect();
        rail(&k.side, &mut k.body, &path, 0.012, -0.004, 0.004, strip);
    }
    // ── the roof ──
    let nr = if k.close { 16 } else { 6 };
    // A glass roof on some expensive ones.
    let sun = upscale && h % 3 != 0 && !pickup;
    k.roof.panel(&mut k.body, &dense(&house.roof(), k.seg), roof_c, 0.0, None, false);
    if sun {
        let p = rounded(&[open(roof_f - 0.12, 0.0), pt(roof_f - 0.12, 0.40), pt(roof_r + 0.45, 0.40), open(roof_r + 0.45, 0.0)], &[0.0, 0.05, 0.05, 0.0]);
        k.roof.panel(&mut k.body, &dense(&p, k.seg), gloss, 0.0015, k.close.then_some(Hem::Cut { half: 0.003, roll: 0.002, depth: 0.004, wall: None, floor: Some(GAP) }), false);
    }
    if k.close {
        // The ditch along the roof where the side pressing meets it.
        let (xa, xb) = (house.gut[0].x - 0.05, house.gut[house.gut.len() - 1].x + 0.03);
        let path: Vec<Vec2> = (0..=nr).map(|i| lerp(xa, xb, i as f32 / nr as f32)).map(|x| Vec2::new(x, line_z(&house.gut, x) - 0.035)).collect();
        rail(&k.roof, &mut k.body, &path, 0.012, -0.002, 0.0015, rubber);
    }
    // ── the windshield and the back glass ──
    for front in [true, false] {
        let s = if front { &k.screen } else { &k.back };
        let (o, ang, dir) = if front { (Vec3::new(cab_f, f.cowl, 0.0), f.rake_f, 1.0) } else { (Vec3::new(cab_r, f.back_y(), 0.0), f.rake_r, -1.0) };
        let u = Vec3::new(-dir * ang.cos(), ang.sin(), 0.0);
        let up = |p: Vec3| Vec2::new(p.z, (p - o).dot(u));
        let posts: Vec<Vec2> = if front { house.ap.iter().map(|&p| up(p)).collect() } else { house.cp.iter().rev().map(|&p| up(p)).collect() };
        let over: Vec<Vec2> = (if front { &house.hf } else { &house.hr }).iter().map(|&p| up(p)).collect();
        let edge_in = if front { 0.028 } else if trunk { 0.05 } else { 0.10 };
        // Its upper edge, a hand under the roof's.
        let top = |z: f32| -> f32 {
            let i = over.partition_point(|p| p.x < z).clamp(1, over.len() - 1);
            let (a, b) = (over[i - 1], over[i]);
            lerp(a.y, b.y, ((z - a.x) / (b.x - a.x).max(1e-4)).clamp(0.0, 1.0)) - if front { 0.015 } else { 0.035 }
        };
        // The pane: up beside the pillar, across under the roof.
        let at_s = |s: f32| -> f32 {
            let i = posts.partition_point(|p| p.y < s).clamp(1, posts.len() - 1);
            let (a, b) = (posts[i - 1], posts[i]);
            lerp(a.x, b.x, ((s - a.y) / (b.y - a.y).max(1e-4)).clamp(-0.5, 1.5))
        };
        // Its foot: behind the cowl, along the trunk lid or the tailgate's
        // edge, or over a pickup's bed.
        let foot = |z: f32| -> f32 {
            if front {
                -0.012
            } else if pickup {
                0.03
            } else {
                let x = f.back_foot(z);
                (f.deck(x, z) - f.back_y()) / f.rake_r.sin() - 0.015
            }
        };
        let zc = (0..4).fold(0.6, |z, _| at_s(foot(z)) - edge_in);
        let base = foot(zc);
        let nn = if k.close { 8 } else { 3 };
        let mut p: Vec<Pt> = (0..nn).map(|i| zc * i as f32 / nn as f32).map(|z| open(z, foot(z))).collect();
        let low = p.len();
        let zt = (0..6).fold(0.6, |z, _| at_s(top(z)) - edge_in);
        for i in 0..=nn {
            let s = lerp(base, top(zt), i as f32 / nn as f32);
            p.push(pt(at_s(s) - edge_in, s));
        }
        for i in (0..4).rev() {
            let z = zt * i as f32 / 4.0;
            p.push(pt(z, top(z)));
        }
        let l = p.len();
        p[l - 1].hem = false;
        let radii = std::iter::repeat_n(0.0, low + nn).chain([0.05]).chain(std::iter::repeat_n(0.0, 5)).collect::<Vec<f32>>();
        let pane = dense(&rounded(&p, &radii), k.seg * 1.3);
        if k.close {
            s.panel(&mut k.glass, &pane, cover_dark(if front { 0.13 } else { priv_a }), -0.004, None, false);
            // The black print around the edge, from the middle line around to
            // the middle line.
            let end = pane.iter().rposition(|q| q.q.x > 1e-3).map_or(0, |i| i + 1);
            edge_print(s, &mut k.body, &pane[..(end + 1).min(pane.len())], if front { 0.045 } else { 0.04 }, gloss, -0.006);
        } else {
            s.panel(&mut k.body, &pane, glass_c, -0.004, None, false);
        }
        // The pillar's face and the header around it: from the middle line
        // up over the pane, out along the roof's edge, down the pillar.
        let mut q: Vec<Pt> = p.iter().skip(low).rev().copied().collect();
        // (`p` runs from the pane's foot up its side and in to the middle.)
        let l = q.len();
        q[l - 1].hem = false;
        for i in (0..l - 1).rev() {
            // Each edge keeps its hem though the outline runs the other way.
            q[i].hem = true;
        }
        // Down into the shoulder, and no farther: the tail's rounded corner
        // is close behind it. (A pickup's comes down behind the bed.)
        let mut foot = base - 0.004;
        while foot > base - 0.05 && (pickup || f.low(s.at(Vec2::new(at_s(foot), foot)).0) > -0.008) {
            foot -= 0.004;
        }
        q.push(open(at_s(foot), foot));
        q.extend(posts.iter().filter(|p| p.y > foot + 0.01).map(|p| open(p.x, p.y)));
        q.extend(over[..over.len() - 1].iter().rev().map(|p| open(p.x, p.y)));
        let mut round = radii[low..].to_vec();
        round.reverse();
        let e = q.len() - round.len();
        round.extend(std::iter::repeat_n(0.0, e));
        let c = if front && upscale { gloss } else { paint };
        s.panel(&mut k.body, &dense(&rounded(&q, &round), k.seg * 1.3), c, 0.0, k.close.then_some(Hem::lip(0.003, 0.012, Some(rubber))), false);
        if k.close {
            s.panel(&mut k.body, &dense(&rounded(&q, &round), k.seg * 2.6), liner, -0.016, None, true);
        }
    }
}

/// A printed edge along an open path (the pane's own edge, without the
/// middle line), black from inside as well.
fn edge_print(s: &Sheet, m: &mut MeshData, q: &[Pt], w: f32, c: [f32; 4], lift: f32) {
    let n = q.len();
    if n < 3 {
        return;
    }
    let from = m.indices.len();
    let mid = Vec2::new(0.0, q.iter().map(|p| p.q.y).sum::<f32>() / n as f32);
    let inner: Vec<Vec2> = (0..n)
        .map(|i| {
            let d = (q[(i + 1).min(n - 1)].q - q[i.saturating_sub(1)].q).normalize_or_zero().perp();
            let d = if d.dot(mid - q[i].q) < 0.0 { -d } else { d };
            q[i].q + d * w
        })
        .collect();
    for i in 0..n - 1 {
        let v = [q[i].q, q[i + 1].q, inner[i + 1], inner[i]].map(|p| {
            let (p, n) = s.at(p);
            (p + n * lift, n)
        });
        strip4(m, v, c);
    }
    other_side(m, from, c);
}

/// Clear glass: how much of what is behind it it holds back.
fn cover_dark(a: f32) -> [f32; 4] {
    let c = cover([0.012, 0.016, 0.018], a);
    part([c[0], c[1], c[2]], kind::GLASS, a)
}

/// Cut a polygon to `x >= at` (`keep_right`) or `x <= at`.
fn clip_x(poly: &[Vec2], at: f32, keep_right: bool, out: &mut Vec<Vec2>) {
    out.clear();
    let s = |p: Vec2| if keep_right { p.x - at } else { at - p.x };
    let n = poly.len();
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let (a, b) = (s(p), s(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            out.push(p.lerp(q, a / (a - b)));
        }
    }
}

/// How deep a car's wheel wells are.
pub(super) const WELL: f32 = 0.42;

/// The wheel well: a dark liner over the wheel and the wall behind it.
fn well(k: &mut Kit, ax: f32, ra: f32, cy: f32) {
    let f = k.f;
    let dark = part(UNDER, kind::ROUGH, 0.35);
    let deep = part(UNDER, kind::ROUGH, 0.12);
    let zi = f.d.hw - WELL;
    let ring = well_ring(Vec2::new(ax, cy), ra, f.sill.at(ax), k.close);
    for w in ring.windows(2) {
        let p = |v: Vec2, z: f32| Vec3::new(v.x, v.y, z);
        let nn = |v: Vec2| (Vec3::new(ax, cy, 0.0) - Vec3::new(v.x, v.y, 0.0)).normalize_or(-Vec3::Y);
        let zo = |v: Vec2| k.wrap.at(Vec2::new(k.g.along(v.x), v.y + 0.004)).0.z - 0.014;
        let (a, b) = (w[0], w[1]);
        let zm = f.d.hw - 0.16;
        strip4(&mut k.body, [(p(a, zo(a)), nn(a)), (p(b, zo(b)), nn(b)), (p(b, zm), nn(b)), (p(a, zm), nn(a))], dark);
        strip4(&mut k.body, [(p(a, zm), nn(a)), (p(b, zm), nn(b)), (p(b, zi), nn(b)), (p(a, zi), nn(a))], deep);
    }
    let wall: Vec<Vec3> = ring.iter().map(|v| Vec3::new(v.x, v.y, zi)).collect();
    fan(&mut k.body, &wall, Vec3::Z, deep);
}

/// The floor under the car.
fn underside(k: &mut Kit) {
    let f = k.f;
    let c = part(UNDER, kind::ROUGH, 0.25);
    let y = |x: f32| f.sill.at(x) + 0.03;
    for w in lines(f.d.rx + 0.12, f.d.fx - 0.12, 0.8).windows(2) {
        for n in [Vec3::Y, -Vec3::Y] {
            let z = |x: f32| {
                // Kept clear of the wheels.
                let near = [f.d.ax_f, f.d.ax_r].iter().any(|a| (x - a).abs() < f.arch + 0.1);
                if near { f.d.hw - 0.43 } else { f.half(x, f.sill.at(x)) - 0.02 }
            };
            let zm = z((w[0] + w[1]) * 0.5).min(z(w[0])).min(z(w[1]));
            let p = |x: f32, z: f32| (Vec3::new(x, y(x), z), n);
            strip4(&mut k.body, [p(w[0], 0.0), p(w[1], 0.0), p(w[1], zm), p(w[0], zm)], c);
        }
    }
}

// ── what is fixed to the body ───────────────────────────────────────────────

/// Mirrors, handles, wipers, antenna, side lamps, exhaust; rust on worn cars.
fn fittings(k: &mut Kit, m: &VehicleModel, col: [f32; 3], doors: Doors) {
    let f = k.f;
    let CarDims { tall, cab_f, roof_r, .. } = f.d;
    let (cheap, upscale) = (m.class == VehicleClass::Cheap, m.class == VehicleClass::Expensive);
    let paint = part(col, kind::PAINT, 1.0);
    let gloss = part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0);
    let black = part(TRIM, kind::TRIM, 1.0);
    let chrome = part(CHROME, kind::CHROME, 1.0);
    // ── mirrors ──
    let house = &k.house;
    let mx = house.x0 + 0.035;
    let my = f.belt.at(mx) + if tall { 0.115 } else { 0.090 };
    let z0 = f.glass_half(mx, my);
    let shell = if cheap { black } else if upscale && k.look % 2 == 0 { gloss } else { paint };
    let c = Vec3::new(mx, my, z0 + 0.150);
    let turn = glam::Quat::from_rotation_y(0.16);
    let (hh, hz) = if tall { (0.088, 0.108) } else { (0.068, 0.102) };
    puff(&mut k.body, c, turn, Vec3::new(0.056, hh, hz), 0.050, if k.close { 3 } else { 1 }, shell);
    puff(&mut k.body, c - Vec3::new(0.0, hh * 0.72, 0.0), turn, Vec3::new(0.050, 0.022, hz * 0.92), 0.018, 1, black);
    // Its foot on the black corner of the door.
    hose(&mut k.body, &[(Vec3::new(mx + 0.01, my - 0.052, z0 - 0.015), 0.030), (Vec3::new(mx + 0.005, my - 0.050, z0 + 0.075), 0.022)], if k.close { 8 } else { 5 }, false, black);
    let back = turn * -Vec3::X;
    let side = turn * Vec3::Z;
    if k.close {
        let ring: Vec<Vec3> = (0..20).map(|i| i as f32 / 20.0 * std::f32::consts::TAU).map(|t| {
            // A rounded rectangle.
            let (x, y) = (t.cos(), t.sin());
            let q = (x.abs().powf(3.4) + y.abs().powf(3.4)).powf(-1.0 / 3.4);
            c + back * 0.0572 + side * (x * q * (hz - 0.013)) + Vec3::Y * (y * q * (hh - 0.013))
        }).collect();
        fan(&mut k.body, &ring, back, part([0.72, 0.75, 0.80], kind::CHROME, 1.0));
        // The turn signal in its front edge.
        hose(&mut k.body, &[(c + turn * Vec3::new(0.050, 0.004, -0.02), 0.007), (c + turn * Vec3::new(0.040, 0.004, hz - 0.035), 0.007)], 5, true, part([0.55, 0.24, 0.05], kind::GLOSS_BLACK, 1.0));
        // The corner's black triangle.
        let y0 = f.belt.at(mx) + 0.004;
        let tri = [open(house.x0 - 0.035, y0), open(house.x0 + 0.075, y0), open(house.x0 - 0.015, y0 + 0.115)];
        k.side.panel(&mut k.body, &dense(&tri, k.seg), black, 0.003, None, false);
    }
    // ── handles ──
    let hy = |x: f32| f.crease.at(x) + if tall { 0.045 } else { 0.035 };
    let mut at = vec![doors.bp + 0.13];
    if !doors.two {
        at.push(doors.rd + 0.15);
    }
    for x in at {
        let y = hy(x).min(f.belt.at(x) - 0.055);
        let g = k.g;
        if !k.close {
            k.wrap.panel(&mut k.body, &[open(g.along(x - 0.08), y - 0.012), open(g.along(x + 0.08), y - 0.012), open(g.along(x + 0.08), y + 0.012), open(g.along(x - 0.08), y + 0.012)], if upscale { chrome } else { part(mul(col, 0.8), kind::PAINT, 0.8) }, 0.006, None, false);
            continue;
        }
        // The hollow behind it, and the bar on its two feet.
        let hollow = rounded(&[pt(g.along(x - 0.055), y - 0.021), pt(g.along(x + 0.055), y - 0.021), pt(g.along(x + 0.055), y + 0.021), pt(g.along(x - 0.055), y + 0.021)], &[0.018]);
        k.wrap.panel(&mut k.body, &dense(&hollow, k.seg), part(mul(col, 0.35), kind::PAINT, 0.35), 0.0008, None, false);
        let bar = if upscale { chrome } else if cheap { black } else { paint };
        let (p, n) = k.wrap.at(Vec2::new(g.along(x), y));
        let rot = glam::Quat::from_rotation_arc(Vec3::Z, n);
        puff(&mut k.body, p + n * 0.026, rot, Vec3::new(0.088, 0.0125, 0.0075), 0.0072, 2, bar);
        for s in [-1.0f32, 1.0] {
            puff(&mut k.body, p + n * 0.012 + Vec3::X * (s * 0.076), rot, Vec3::new(0.013, 0.010, 0.014), 0.006, 1, bar);
        }
    }
    if !k.close {
        return;
    }
    // ── wipers, resting along the foot of the windshield ──
    for (z0, z1) in [(0.04f32, 0.62f32), (-0.62, -0.06)] {
        // The blade from its inner to its outer end, the arm over it from
        // its shaft in the cowl near the outer end.
        let on = |z: f32, s: f32, off: f32| {
            let (p, n) = k.screen.at(Vec2::new(z, s));
            p + n * off
        };
        let s = |z: f32| 0.040 + 0.040 * ((z - z0) / (z1 - z0));
        let blade: Vec<(Vec3, f32)> = (0..=5).map(|i| lerp(z0, z1, i as f32 / 5.0)).map(|z| (on(z, s(z), 0.009), 0.0055)).collect();
        hose(&mut k.whole, &blade, 4, true, black);
        let zm = (z0 + z1) * 0.5;
        let arm = [(on(z1 + 0.02, -0.035, 0.012), 0.012), (on(z1 - 0.06, 0.006, 0.022), 0.008), (on(zm, s(zm), 0.018), 0.006)];
        hose(&mut k.whole, &arm, 5, true, black);
    }
    // ── the antenna ──
    if m.body != BodyType::Pickup && !cheap {
        let x = roof_r + 0.16;
        let y = f.roof_y(x, 0.0);
        let fin = [(0.070f32, 0.0f32), (-0.055, 0.0), (-0.060, 0.030), (-0.045, 0.048), (-0.020, 0.040)];
        for s in [-1.0f32, 1.0] {
            let ring: Vec<Vec3> = fin.iter().map(|&(dx, dy)| Vec3::new(x + dx, y - 0.004 + dy, s * 0.016 * (1.0 - dy / 0.06))).collect();
            fan(&mut k.whole, &ring, Vec3::new(0.0, 0.25, s).normalize(), if upscale { gloss } else { paint });
        }
        hose(&mut k.whole, &fin.iter().map(|&(dx, dy)| (Vec3::new(x + dx, y - 0.004 + dy, 0.0), 0.007)).collect::<Vec<_>>(), 5, true, if upscale { gloss } else { paint });
    } else if m.body != BodyType::Pickup {
        let (x, z) = (roof_r + 0.10, 0.0);
        hose(&mut k.whole, &[(Vec3::new(x, f.roof_y(x, z), z), 0.010), (Vec3::new(x - 0.03, f.roof_y(x, z) + 0.05, z), 0.004), (Vec3::new(x - 0.20, f.roof_y(x, z) + 0.30, z), 0.002)], 4, true, black);
    }
    // ── the side lamp behind the wheel arch ──
    let (sx, sy) = (f.d.ax_f - f.arch - 0.115, f.crease.at(f.d.ax_f - 0.5) - 0.045);
    if sx > cab_f - 0.05 && !upscale {
        let g = k.g;
        let ring = rounded(&[pt(g.along(sx - 0.030), sy - 0.010), pt(g.along(sx + 0.030), sy - 0.010), pt(g.along(sx + 0.030), sy + 0.010), pt(g.along(sx - 0.030), sy + 0.010)], &[0.009]);
        k.wrap.panel(&mut k.body, &dense(&ring, k.seg), part([0.60, 0.22, 0.02], kind::GLOSS_BLACK, 1.0), 0.003, Some(Hem::lip(0.002, 0.004, None)), false);
    }
}
