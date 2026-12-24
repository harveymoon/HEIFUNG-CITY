//! [r45-cars] The angular pickup (`BodyType::CyberTruck`): flat planes
//! folded along sharp edges, a crew cab with its bed under a slatted cover,
//! wheel openings cut as trapezoids, rows of light blocks across nose and
//! tail. Every distance is drawn over the same lines ([`TOP`]).

use super::cab::{groove, half_rect, handle_bar, Box5, Eyes, Lamp, Lines, Out, Shell, Window, LINING};
use super::cabin::{seat, steering, Seat, SteeringWheel, Trim};
use super::face::{cover, plate, rail, Fill, Opening};
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;

const FX: f32 = 2.85;
const HW: f32 = 1.0;
/// Its silhouette from the tail to the nose: `x`, height.
const TOP: [(f32, f32); 6] = [(-2.85, 1.30), (-1.02, 1.37), (-0.80, 1.86), (0.52, 1.84), (1.44, 1.20), (2.85, 1.02)];
const WHEELS: [f32; 2] = [1.85, -1.85];
const RADIUS: f32 = 0.44;
/// How deep the boxes are that they stand in.
const WELL: f32 = 0.50;
const SILL: f32 = 0.42;
/// The lower edge of the side windows.
const BELT: f32 = 1.31;

/// The far model.
fn far(b: &mut B, col: [f32; 3]) {
    let rx = -FX;
    b.ext(&[(rx + 0.12, 0.5), (FX - 0.12, 0.5), (FX, 0.75), (FX - 0.02, 1.02), TOP[4], TOP[1], (rx, 1.30)], HW, col);
    let gl = HW - 0.07;
    b.ext(&[(TOP[1].0, TOP[1].1 - 0.02), (TOP[4].0, TOP[4].1 - 0.02), TOP[3], TOP[2]], gl, col);
    slope_quad(&mut b.body, (1.36, 1.27), (0.60, 1.80), gl - 0.10, GLASS);
    for s in [-1.0f32, 1.0] {
        let q = [(-0.82, BELT + 0.05), (1.02, BELT + 0.05), (0.52, 1.76), (-0.64, 1.78)].map(|(x, y)| Vec3::new(x, y, s * (gl + 0.012)));
        b.body.quad_facing(q, Vec3::Z * s, c4(GLASS));
    }
    let q = [(-0.985, -0.7), (-0.985, 0.7), (-0.71, 0.66), (-0.71, -0.66)].map(|(x, z): (f32, f32)| Vec3::new(x - 0.012, 1.37 + (x + 1.02) * 1.361 + 0.008, z));
    b.body.quad_facing(q, Vec3::new(-0.8, 0.6, 0.0), c4(GLASS));
    // Black cladding along the foot.
    b.ext(&[(rx + 0.1, 0.38), (FX - 0.1, 0.38), (FX - 0.1, 0.60), (rx + 0.1, 0.60)], HW + 0.02, TRIM);
    b.lamp(FX, 0.89, 0.0, HW * 1.8, 0.05, 1.0, HEAD);
    b.lamp(rx, 1.15, 0.0, HW * 1.8, 0.06, -1.0, TAIL);
}

/// The truck at any distance.
pub(super) fn draw(b: &mut B, col: [f32; 3]) {
    b.roof = Some((-0.05, 1.845, 0.72));
    match b.near {
        None => far(b, col),
        Some(d) => near(b, d, col),
    }
    for x in WHEELS {
        b.axle(x, HW + 0.03, RADIUS, 0.29);
    }
}

/// A wheel opening: its outline from the back of the sill around to the
/// front, `out` wider.
fn arch(ax: f32, out: f32) -> Vec<Vec2> {
    let top = RADIUS * 2.0 + 0.10 + out;
    [(-0.62 - out * 1.1, SILL), (-0.38 - out * 0.7, top), (0.38 + out * 0.7, top), (0.62 + out * 1.1, SILL)].map(|(x, y)| Vec2::new(ax + x, y)).to_vec()
}

fn near(b: &mut B, d: NearDetail, col: [f32; 3]) {
    let m = *b.m;
    let close = d.close();
    let shell = Shell {
        nose: Curve::folded(&[(SILL, FX - 0.17), (0.62, FX - 0.02), (0.92, FX), (1.05, FX - 0.02)], 0.012),
        tail: Curve::folded(&[(SILL, -FX + 0.15), (0.62, -FX + 0.02), (1.08, -FX), (1.34, -FX + 0.04)], 0.012),
        wide: Curve::folded(&[(SILL, HW - 0.06), (0.62, HW - 0.012), (1.00, HW), (1.30, HW - 0.022), (1.88, HW - 0.185)], 0.010),
        roof: Curve::folded(&TOP, 0.016),
        hw: HW,
        y0: SILL,
        bow: 0.05,
        bow_back: 0.012,
        crown: 0.010,
        rf: 0.035,
        re: 0.022,
        rb: 0.030,
    };
    let l = Lines::of(&shell, close);
    let dist = |q: Vec3| shell.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::with_step(&shell, &l, &skin, close, if close { 0.24 } else { 0.8 });
    let paint = part(col, kind::PAINT, 1.0);
    let black = part(TRIM, kind::TRIM, 1.0);
    let hem = close.then_some(Hem::CUT);
    let (mut o, mut one) = (Out::default(), Out::default());
    let look = look_hash(&m);
    // ── the side ──
    let under_roof = |x1: f32, x0: f32, gap: f32| -> Vec<Pt> {
        let mut xs = lines(x1, x0, 0.16);
        xs.extend([TOP[2].0, TOP[3].0].into_iter().filter(|x| *x < x1 - 0.02 && *x > x0 + 0.02));
        xs.sort_by(|a, b| b.total_cmp(a));
        xs.into_iter().map(|x| pt(x, l.side_top(x) - gap)).collect()
    };
    let door = |x0: f32, x1: f32| -> Vec<Pt> {
        let mut p = vec![pt(x0, 0.635), pt(x1, 0.635)];
        p.extend(under_roof(x1, x0, 0.016));
        p
    };
    let glass = |x0: f32, x1: f32, dark: f32| -> Window {
        let mut p = vec![pt(x0, BELT), pt(x1, BELT)];
        p.extend(under_roof(x1, x0, 0.070));
        Window { ring: rounded(&p, &[0.012]), dark, print: 0.0 }
    };
    // (Two doors, one opening in the body: they meet at `POST`.)
    const POST: f32 = -0.08;
    let panels = [(door(-0.94, 1.06), paint)];
    let windows = [glass(-0.03, 1.00, 0.24), glass(-0.88, -0.13, 0.52)];
    let cuts = WHEELS.map(|x| arch(x, 0.0));
    let mut order = cuts.to_vec();
    order.sort_by(|a, b| a[0].x.total_cmp(&b[0].x));
    let outline = l.side_cut(SILL, &order);
    bx.face(&bx.side, &mut o, &outline, &panels, &windows, &[], paint);
    let y = |k: fn(f32, f32) -> f32| panels[0].0.iter().filter(|p| (p.q.x - POST).abs() < 0.6).map(|p| p.q.y).reduce(k).unwrap_or(1.0);
    groove(&bx.side, &mut o.body, &[Vec2::new(POST, y(f32::min)), Vec2::new(POST, y(f32::max) - 0.01)]);
    for x in WHEELS {
        // Its flare, and the box the wheel stands in.
        let path = arch(x, 0.020);
        rail(&bx.side, &mut o.body, &path, 0.066, -0.012, 0.030, black);
        cab::liner(&bx, &mut o.body, &arch(x, 0.0), Vec2::new(x, 0.55), WELL);
    }
    // Cladding along the foot between the wheels, black corners beyond.
    let path: Vec<Vec2> = lines(WHEELS[1] + 0.70, WHEELS[0] - 0.70, 0.5).into_iter().map(|x| Vec2::new(x, 0.515)).collect();
    rail(&bx.side, &mut o.body, &path, 0.175, -0.010, 0.014, black);
    let (a, z) = (WHEELS[0] + 0.60, WHEELS[1] - 0.60);
    for q in [
        [open(a + 0.05, SILL), open(l.side_front(SILL), SILL), open(l.side_front(0.62), 0.62), open(a - 0.04, 0.62)],
        [open(l.side_back(SILL), SILL), open(z - 0.05, SILL), open(z + 0.04, 0.62), open(l.side_back(0.62), 0.62)],
    ] {
        bx.side.panel(&mut o.body, &dense(&q, bx.seg), black, 0.003, None, false);
    }
    if close {
        for (x, y) in [(0.02, 1.225), (-0.84, 1.225)] {
            handle_bar(&bx.side, &mut o.body, Vec2::new(x + 0.12, y), 0.085, black);
        }
        // The charging flap on the front fender.
        let flap = rounded(&[pt(1.20, 1.00), pt(1.38, 1.00), pt(1.38, 1.10), pt(1.20, 1.10)], &[0.012]);
        let edge: Vec<Vec2> = flap.iter().chain(flap.first()).map(|p| p.q).collect();
        rail(&bx.side, &mut o.body, &edge, 0.005, -0.002, 0.0012, GAP);
        // The turn signal ahead of the front wheel.
        rail(&bx.side, &mut o.body, &[Vec2::new(2.52, 0.88), Vec2::new(2.68, 0.88)], 0.022, -0.002, 0.004, part([0.62, 0.20, 0.015], kind::GLOSS_BLACK, 1.0));
    }
    // ── the top ──
    let edge = |x: f32| l.top_side(x);
    // A window over the middle line between two places, `in_` from the edge.
    let over = |xb: f32, xf: f32, in_: f32| -> Vec<Pt> { rounded(&[pt(xb, 0.0), pt(xb, edge(xb) - in_), pt(xf, edge(xf) - in_), open(xf, 0.0)], &[0.0, 0.03, 0.03, 0.0]) };
    let ring = |notch: &[Pt]| -> Vec<Pt> {
        // The same as an outline of its own.
        let mut r: Vec<Pt> = notch.to_vec();
        let n = r.len();
        r[n - 1].hem = false;
        r
    };
    let (lid, screen, rear, bed) = (over(1.52, 2.70, 0.09), over(0.59, 1.35, 0.075), over(-0.98, -0.70, 0.085), over(-2.72, -1.12, 0.085));
    let far_end = l.gut[l.gut.len() - 1].x;
    let front_end = l.gut[0].x;
    if close {
        for (x0, x1, notch) in [(1.47, front_end, &lid), (0.44, 1.47, &screen), (-0.58, 0.44, &Vec::new()), (-1.07, -0.58, &rear), (far_end, -1.07, &bed)] {
            bx.top.panel(&mut o.body, &dense(&l.roof_part(x0, x1, notch), bx.seg), paint, 0.0, hem, false);
        }
        bx.top.panel(&mut o.body, &dense(&ring(&lid), bx.seg), paint, 0.0, hem, false);
        bx.pane(&bx.top, &mut o, &Window { ring: ring(&screen), dark: 0.14, print: 0.045 });
        bx.pane(&bx.top, &mut o, &Window { ring: ring(&rear), dark: 0.52, print: 0.030 });
        // The bed's cover: slats that roll up behind the cab.
        bx.top.panel(&mut o.body, &dense(&ring(&bed), bx.seg), black, -0.004, hem, false);
        for x in lines(-2.65, -1.19, 0.146) {
            rail(&bx.top, &mut o.body, &[Vec2::new(x, 0.0), Vec2::new(x, (edge(x) - 0.12) * 0.5), Vec2::new(x, edge(x) - 0.12)], 0.118, -0.006, 0.008, part([0.045, 0.046, 0.05], kind::TRIM, 1.0));
        }
        // Two pressed lines on the hood, the wiper.
        groove(&bx.top, &mut o.body, &[Vec2::new(2.64, 0.46), Vec2::new(1.58, 0.52)]);
        let on = |x: f32, z: f32, off: f32| {
            let (p, n) = bx.top.at(Vec2::new(x, z.abs()));
            Vec3::new(p.x, p.y, z) + Vec3::new(n.x, n.y, 0.0) * off
        };
        hose(&mut one.body, &(0..=8).map(|i| lerp(-0.70, 0.52, i as f32 / 8.0)).map(|z| (on(1.315, z, 0.012), 0.006)).collect::<Vec<_>>(), 4, true, black);
        hose(&mut one.body, &[(on(1.42, 0.60, 0.012), 0.014), (on(1.33, 0.30, 0.022), 0.009), (on(1.315, 0.02, 0.018), 0.006)], 5, true, black);
    } else {
        bx.top.panel(&mut o.body, &dense(&l.roof(), bx.seg), paint, 0.0, None, false);
        let dark = part(GLASS, kind::GLASS, 1.0);
        bx.top.panel(&mut o.body, &dense(&ring(&screen), bx.seg), dark, 0.006, None, false);
        bx.top.panel(&mut o.body, &dense(&ring(&rear), bx.seg), dark, 0.006, None, false);
        bx.top.panel(&mut o.body, &dense(&ring(&bed), bx.seg), black, 0.004, None, false);
        let line = ring(&lid);
        bx.top.band(&mut o.body, &dense(&line, bx.seg), 0.012, GAP, 0.004);
    }
    bx.bends(&mut o.body, paint, paint, paint, false);
    // ── nose and tail ──
    ends(&bx, &mut o, &mut one, paint, black, look);
    // ── mirrors ──
    let (p, _) = bx.side.at(Vec2::new(1.00, BELT + 0.06));
    let c = p + Vec3::new(0.05, 0.05, 0.135);
    puff(&mut o.body, c, Quat::from_rotation_y(-0.16), Vec3::new(0.055, 0.070, 0.100), 0.014, 1, paint);
    hose(&mut o.body, &[(p + Vec3::new(0.01, -0.01, -0.01), 0.022), (c - Vec3::new(0.0, 0.05, 0.03), 0.020)], 5, true, black);
    let back = Quat::from_rotation_y(-0.16) * -Vec3::X;
    let (u, v) = (Quat::from_rotation_y(-0.16) * Vec3::Z * 0.086, Vec3::Y * 0.056);
    let f = c + back * 0.0565;
    strip4(&mut o.body, [(f - u - v, back), (f + u - v, back), (f + u + v, back), (f - u + v, back)], part([0.62, 0.65, 0.68], kind::CHROME, 1.0));
    cab::under(&bx, &mut o.body, &WHEELS.map(|x| (x, 0.64)));
    if close {
        let from = b.body.positions.len();
        cabin(b, &bx, &mut o, &windows, (&screen, &rear), &m);
        clear_wells(&mut b.body, from, &WHEELS.map(|x| (Vec2::new(x, 0.55), 0.62)), HW - WELL);
    }
    o.both(b);
    one.once(b);
    if m.tuned {
        let neon = at(&b.pal.vehicle_neon, m.paint as usize);
        b.underglow(FX * 1.7, HW * 1.05, neon);
    }
}

/// The nose and the tail: a slot with light blocks across each, lamps,
/// bumpers of black plastic, plates.
fn ends(bx: &Box5, o: &mut Out, one: &mut Out, paint: [f32; 4], black: [f32; 4], look: u64) {
    let close = bx.close;
    let lip = Hem::lip(0.004, 0.014, None);
    let slot = |y: (f32, f32)| Opening { ring: half_rect(0.89, 0.89, y, 0.010), depth: 0.045, fill: Fill::Dark, bars: black, frame: None };
    let blocks = |sheet: &Sheet, o: &mut Out, y: (f32, f32), n: usize, c: [f32; 3], out: f32| {
        for i in 0..n {
            let z = lerp(0.05, 0.86, (i as f32 + 0.5) / n as f32);
            let (p, _) = sheet.at(Vec2::new(z, (y.0 + y.1) * 0.5));
            let h = Vec3::new(0.008, (y.1 - y.0) * 0.5 - 0.022, 0.81 / n as f32 * 0.5 - 0.010);
            puff(&mut o.lights, p - Vec3::X * out * 0.020, ID, h, 0.006, 1, c4(c));
        }
    };
    let level = |sheet: &Sheet, m: &mut MeshData, parts: Vec<Vec<Pt>>| {
        for q in parts {
            let (low, high) = cut_level(&q, 0.62);
            for (parts, c) in [(low, black), (high, paint)] {
                for q in parts {
                    sheet.panel(m, &dense(&q, bx.seg), c, 0.0, close.then_some(lip), false);
                }
            }
        }
    };
    // ── the nose ──
    let sheet = &bx.front;
    let bar = slot((0.830, 0.930));
    let intake = Opening { ring: half_rect(0.40, 0.46, (0.465, 0.575), 0.015), depth: 0.05, fill: Fill::Mesh(0.030), bars: black, frame: None };
    let lamp = Lamp { z: (0.52, 0.86), y: (0.665, 0.775), slant: 0.0, eyes: if look % 2 == 0 { Eyes::Slim } else { Eyes::Twin } };
    let outline = bx.l.end(SILL, true);
    if close {
        level(sheet, &mut o.body, carve(&cab::notched(&outline, &[&bar.ring, &intake.ring]), &[lamp.ring()]));
    } else {
        level(sheet, &mut o.body, vec![outline]);
    }
    bar.draw(sheet, &mut o.body, close, bx.seg);
    intake.draw(sheet, &mut o.body, close, bx.seg);
    lamp.draw(bx, sheet, o);
    if close {
        blocks(sheet, o, (0.830, 0.930), 7, mul(HEAD, 0.75), 1.0);
        sheet.panel(&mut o.glass, &dense(&bar.ring, bx.seg), cover([0.02, 0.022, 0.025], 0.06), -0.001, None, false);
        // Tow loops and the plate under the bumper.
        let (p, _) = sheet.at(Vec2::new(0.60, 0.52));
        let loop_: Vec<(Vec3, f32)> = (0..=8).map(|i| i as f32 / 8.0 * std::f32::consts::PI).map(|t| (p + Vec3::new(0.055 * t.sin() - 0.01, 0.0, 0.05 * t.cos()), 0.012)).collect();
        hose(&mut o.body, &loop_, 6, true, part([0.42, 0.03, 0.02], kind::GLOSS_BLACK, 1.0));
        puff(&mut one.body, Vec3::new(FX - 0.33, SILL - 0.01, 0.0), Quat::from_rotation_z(0.10), Vec3::new(0.20, 0.010, 0.44), 0.006, 1, part([0.36, 0.365, 0.375], kind::ALLOY, 0.8));
    } else {
        let q = |z: f32, y: f32| (Vec3::new(sheet.at(Vec2::new(z, y)).0.x + 0.006, y, z), Vec3::X);
        strip4(&mut o.lights, [q(0.0, 0.855), q(0.86, 0.855), q(0.86, 0.905), q(0.0, 0.905)], c4(HEAD));
    }
    plate(sheet, &mut one.body, Vec2::new(0.0, 0.72), false, look);
    // ── the tail ──
    let sheet = &bx.back;
    let bar = slot((1.105, 1.200));
    let gate = half_rect(0.84, 0.84, (0.665, 1.070), 0.015);
    let outline = bx.l.end(SILL, false);
    if close {
        level(sheet, &mut o.body, vec![cab::notched(&outline, &[&bar.ring, &gate])]);
        sheet.panel(&mut o.body, &dense(&gate, bx.seg), paint, 0.0, Some(Hem::CUT), false);
        blocks(sheet, o, (1.105, 1.200), 9, mul(TAIL, 0.9), -1.0);
        sheet.panel(&mut o.glass, &dense(&bar.ring, bx.seg), cover([0.26, 0.006, 0.006], 0.40), -0.001, None, false);
        handle_bar(sheet, &mut o.body, Vec2::new(0.0, 1.03), 0.12, black);
        for z in [0.70f32] {
            let (p, _) = sheet.at(Vec2::new(z, 0.54));
            puff(&mut o.body, p, ID, Vec3::new(0.006, 0.022, 0.075), 0.005, 1, part([0.42, 0.012, 0.010], kind::GLOSS_BLACK, 1.0));
        }
    } else {
        level(sheet, &mut o.body, vec![outline]);
        let q = |z: f32, y: f32| (Vec3::new(sheet.at(Vec2::new(z, y)).0.x - 0.010, y, z), -Vec3::X);
        strip4(&mut o.lights, [q(0.0, 1.125), q(0.86, 1.125), q(0.86, 1.180), q(0.0, 1.180)], c4(TAIL));
        sheet.band(&mut o.body, &dense(&gate, bx.seg), 0.012, GAP, 0.004);
    }
    bar.draw(sheet, &mut o.body, close, bx.seg);
    plate(sheet, &mut one.body, Vec2::new(0.0, 0.84), true, look);
}

/// Behind the glass.
fn cabin(b: &mut B, bx: &Box5, o: &mut Out, windows: &[Window], (screen, rear): (&[Pt], &[Pt]), m: &VehicleModel) {
    let l = bx.l;
    let t = Trim::of(m);
    let (floor, wall, nose) = (0.60, -1.00, 1.40);
    // ── linings ──
    let inside: Vec<Pt> = l.side_cut(SILL, &[]).into_iter().map(|q| open(q.q.x.clamp(wall, nose), q.q.y.max(floor - 0.05))).collect();
    bx.lining(&bx.side, &mut o.body, &inside, windows, BELT - 0.02, t.panel, t.liner);
    for (x0, x1, notch, c) in [(0.44, nose, screen, t.black), (-0.62, 0.44, &[][..], t.liner), (-1.05, -0.62, rear, t.liner)] {
        let ring: Vec<Pt> = l.roof_part(x0, x1, notch).into_iter().map(|q| Pt { hem: false, ..q }).collect();
        bx.top.panel(&mut o.body, &dense(&ring, 0.2), c, -LINING, None, true);
    }
    bx.bends(&mut o.body, t.black, t.liner, t.black, true);
    let v = Vec3::new;
    let body = &mut b.body;
    let zi = HW - 0.12;
    let up = Vec3::Y;
    strip4(body, [(v(wall, floor, -zi), up), (v(nose, floor, -zi), up), (v(nose, floor, zi), up), (v(wall, floor, zi), up)], t.carpet);
    // The walls behind the seats and before the feet, up into the lining
    // under the windows.
    for (x, n) in [(wall, Vec3::X), (nose, -Vec3::X)] {
        let edge = l.top_side(x) - 0.02;
        let q = |z: f32, k: f32| (v(x, lerp(floor, bx.top.at(Vec2::new(x, z)).0.y - LINING * 0.8, k), z * lerp((HW - LINING) / edge, 1.0, k)), n);
        let mut half = MeshData::default();
        for w in lines(0.0, edge, 0.25).windows(2) {
            strip4(&mut half, [q(w[0], 0.0), q(w[1], 0.0), q(w[1], 1.0), q(w[0], 1.0)], t.panel);
        }
        both(body, &half);
    }
    // ── seats ──
    let (hip, zs) = (v(0.22, floor + 0.335, 0.0), 0.40);
    let ceiling = 1.785;
    let wheel = SteeringWheel { center: v(hip.x + 0.44, hip.y + 0.245, -zs), radius: 0.180, tilt: 0.42 };
    for z in [-zs, zs] {
        let hip = v(hip.x, hip.y, z);
        seat(body, hip, 0.52, 0.36, &t, true);
        b.seats.push(Seat { hip, recline: 0.36, feet: 0.80, floor, ceiling, wheel: (z < 0.0).then_some(wheel), aft: false });
    }
    for z in [-zs * 1.02, zs * 1.02] {
        let hip = v(-0.44, hip.y - 0.02, z);
        seat(body, hip, 0.52, 0.14, &t, true);
        b.seats.push(Seat { hip, recline: 0.14, feet: 0.56, floor, ceiling, wheel: None, aft: false });
    }
    // ── the dashboard: a flat shelf, a wide screen ──
    puff(body, v(1.12, 1.075, 0.0), ID, v(0.28, 0.070, zi - 0.01), 0.018, 1, t.dash);
    puff(body, v(1.18, 0.86, 0.0), ID, v(0.20, 0.17, zi - 0.03), 0.020, 1, t.panel);
    puff(body, v(0.42, floor + 0.15, 0.0), ID, v(0.46, 0.15, 0.115), 0.018, 1, t.dash);
    puff(body, v(0.835, 1.190, -0.10), Quat::from_rotation_z(-0.16), v(0.010, 0.090, 0.24), 0.008, 1, t.black);
    let n = Quat::from_rotation_z(-0.16) * -Vec3::X;
    let c = v(0.835, 1.190, -0.10) + n * 0.0112;
    let (u, w) = (Vec3::Z * 0.225, Quat::from_rotation_z(-0.16) * Vec3::Y * 0.076);
    strip4(&mut b.lights, [(c - u - w, n), (c + u - w, n), (c + u + w, n), (c - u + w, n)], c4([0.16, 0.24, 0.30]));
    steering(&mut b.body, &wheel, 0.86, &t);
    // The mirror behind the windshield.
    puff(&mut b.body, v(0.60, 1.70, 0.0), Quat::from_rotation_y(0.15), v(0.010, 0.028, 0.110), 0.008, 1, t.black);
}
