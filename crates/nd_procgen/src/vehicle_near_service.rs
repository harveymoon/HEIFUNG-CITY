//! [r45-cars] The emergency services' vehicles, far and near: a
//! black-and-white police sedan (the cars' coachwork with its own marks),
//! an ambulance with a box body on a light truck, and the fire engine under
//! its aerial ladder. No car in the sim wears these liveries: the renderer
//! draws a unit's car as one ([`Service::model`]).

use super::cab::{half_rect, handle_bar, notched, rect, tail_lamp, Box5, Lines, Out, Shell, Window};
use super::face::{plate, rail, walls};
use super::marks;
use super::near::*;
use super::skin::*;
use super::*;


/// Whose unit it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Service {
    Fire,
    Police,
    Ambulance,
}

impl Service {
    pub const ALL: [Service; 3] = [Service::Fire, Service::Police, Service::Ambulance];

    /// The variant its vehicle is drawn as.
    pub fn model(self) -> VehicleModel {
        let (body, livery) = match self {
            Service::Fire => (BodyType::PanelTruck, Livery::Fire),
            Service::Police => (BodyType::Sedan, Livery::Police),
            Service::Ambulance => (BodyType::BoxVan, Livery::Ambulance),
        };
        VehicleModel { class: VehicleClass::Mid, body, livery, ..Default::default() }
    }

    pub fn of(l: Livery) -> Option<Service> {
        match l {
            Livery::Fire => Some(Service::Fire),
            Livery::Police => Some(Service::Police),
            Livery::Ambulance => Some(Service::Ambulance),
            _ => None,
        }
    }

    /// Where its light bar stands on the roof: `x`, its foot, its width.
    fn bar(self) -> (f32, f32, f32) {
        match self {
            Service::Fire => (ENGINE * 0.5 - 1.15, ENGINE_CAB + 0.005, 1.90),
            Service::Police => (-0.22, CarDims::of(&self.model()).roof - 0.01, 1.10),
            Service::Ambulance => (AMBULANCE * 0.5 - 1.10, AMBULANCE_CAB + 0.005, 1.50),
        }
    }

    /// Its lamps' colors, left and right.
    pub fn lamps(self) -> [[f32; 3]; 2] {
        match self {
            Service::Fire => [LAMP_RED, [3.0, 1.6, 0.2]],
            Service::Police => [LAMP_RED, LAMP_BLUE],
            Service::Ambulance => [LAMP_RED, [2.6, 2.6, 2.6]],
        }
    }

    /// The small lamps up at the corners of its body: where, half their
    /// size, and which half they flash with.
    fn corners(self) -> Vec<(Vec3, Vec3, bool)> {
        let (rx, y, hw) = match self {
            Service::Police => return Vec::new(),
            Service::Fire => (-ENGINE * 0.5, 2.64, ENGINE_HW),
            Service::Ambulance => (-AMBULANCE * 0.5, 2.68, AMBULANCE_HW),
        };
        let mut v = Vec::new();
        for s in [-1.0f32, 1.0] {
            v.push((Vec3::new(rx - 0.012, y, s * (hw - 0.26)), Vec3::new(0.016, 0.040, 0.095), s < 0.0));
            v.push((Vec3::new(rx + 0.45, y, s * (hw + 0.010)), Vec3::new(0.095, 0.040, 0.016), s < 0.0));
        }
        v
    }
}

pub const LAMP_RED: [f32; 3] = [3.0, 0.15, 0.1];
pub const LAMP_BLUE: [f32; 3] = [0.15, 0.4, 3.2];

/// [sc-vehicles] An ambulance's box body on a light truck (a "Type III"):
/// 6.7 m long, 2.85 m high.
pub(super) const AMBULANCE: f32 = 6.7;
const AMBULANCE_HW: f32 = 1.10;
const AMBULANCE_CAB: f32 = 2.35;
/// [sc-vehicles] A turntable ladder on a 15 t chassis (Magirus M32L-AS,
/// Rosenbauer L32A-XS): 10 m by 2.5 m, its deck 2.8 m up.
pub(super) const ENGINE: f32 = 10.0;
const ENGINE_HW: f32 = 1.25;
const ENGINE_CAB: f32 = 2.78;
/// The deck the ladder's turntable stands on, and its middle.
pub const ENGINE_DECK: f32 = 2.80;
pub const TURNTABLE_X: f32 = -3.3;

pub(super) const WHITE: [f32; 3] = [0.74, 0.74, 0.725];
const LIME: [f32; 3] = [0.56, 0.66, 0.05];

/// The warning lamps on the roof and the corners, off, and what they flash
/// like.
fn dark_lamps(b: &mut B, s: Service) {
    let (x, y, w) = s.bar();
    let c = s.lamps();
    marks::light_bar(b, x, y, w, c[0], c[1], false);
    for (at, h, left) in s.corners() {
        let k = !left as usize;
        let off = marks::unlit(c[k]);
        let on = &mut b.switched[k];
        if b.near.is_some() {
            skin::puff(on, at, ID, h + Vec3::splat(0.004), 0.012, 1, c4(c[k]));
            skin::puff(&mut b.body, at, ID, h + Vec3::splat(0.012), 0.012, 1, plastic(1.0));
            skin::puff(&mut b.body, at, ID, h, 0.012, 1, part(off, kind::GLOSS_BLACK, 1.0));
        } else if b.detail {
            on.boxed(at, h * 2.0 + Vec3::splat(0.012), 0.0, c4(c[k]));
            b.body.boxed(at, h * 2.0, 0.0, c4(off));
        }
    }
}

/// The ambulance.
pub(super) fn ambulance(b: &mut B) {
    let (fx, rx, hw) = (AMBULANCE * 0.5, -AMBULANCE * 0.5, AMBULANCE_HW);
    let cr = fx - 1.8;
    let r = 0.39;
    let (af, ar) = (fx - 0.9, rx + 1.55);
    let red = [0.52, 0.022, 0.020];
    truck_cab(b, &CabShape::light(fx, cr, 1.0, 0.50, AMBULANCE_CAB, (af, r)), WHITE);
    let (x1, y0, top) = (cr - 0.04, 0.52, 2.85);
    if b.near.is_none() {
        b.ext(&[(rx, y0), (x1, y0), (x1, top), (rx, top)], hw, WHITE);
    }
    b.axle(af, hw - 0.05, r, 0.3);
    b.axle(ar, hw - 0.01, r, 0.3);
    dark_lamps(b, Service::Ambulance);
    let Some(d) = b.near else {
        let (mid, len) = ((rx + x1) * 0.5, x1 - rx);
        for (y, h, c) in [(1.27, 0.30, red), (1.05, 0.10, LIME)] {
            b.sides(mid, y, hw, len, h, c);
            b.back(rx, (y - h * 0.5, y + h * 0.5), 0.0, hw * 2.0, paint(c));
        }
        // The windows: in the crew's door on the right, one on the left, two
        // in the doors behind; the air conditioner on the roof.
        let glass = part(GLASS, kind::GLASS, 1.0);
        for (s, (x0, x1)) in [(1.0f32, (cr - 1.14, cr - 0.50)), (-1.0, (-0.75, 0.10))] {
            b.body.decal(Vec3::new((x0 + x1) * 0.5, 1.96, s * (hw + 0.012)), Vec3::X, Vec3::Y, x1 - x0, 0.68, Vec3::Z * s, glass);
            b.back(rx, (1.62, 2.34), s * 0.44, 0.72, glass);
        }
        b.bx((-0.7, top + 0.06, 0.0), (0.96, 0.20, 1.10), mul(WHITE, 0.9));
        b.lamps(rx, 1.08, hw - 0.14, 0.11, 0.54, -1.0, TAIL);
        return;
    };
    heavy::chassis(b, heavy::Ahead::Axle(af), &[ar], r, hw - 0.12, None);
    let close = d.close();
    let look = 3;
    let s = Shell::boxed((rx, x1), (y0, top), hw, 0.075);
    let l = Lines::of(&s, close);
    let dist = |q: Vec3| s.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::with_step(&s, &l, &skin, close, if close { 0.40 } else { 0.8 });
    let white = paint(WHITE);
    let bands = [(1.00, white), (1.10, paint(LIME)), (1.12, white), (1.42, paint(red)), (f32::MAX, white)];
    let hem = close.then_some(Hem::CUT);
    let arches = [(ar, r + 0.012, r + 0.075)];
    for right in [true, false] {
        let mut o = Out::default();
        // On the right the crew's door with its window, on the left a
        // window; lockers low down on both.
        let door = rect((cr - 1.26, cr - 0.38), (0.64, 2.50), 0.05);
        let window = if right { rect((cr - 1.14, cr - 0.50), (1.60, 2.30), 0.06) } else { rect((-0.75, 0.10), (1.66, 2.30), 0.06) };
        let lockers = if right { vec![rect((rx + 0.12, ar - 0.58), (0.62, 1.86), 0.03)] } else { vec![rect((rx + 0.12, ar - 0.58), (0.62, 2.30), 0.03), rect((0.55, cr - 0.30), (0.62, 1.86), 0.03)] };
        let mut panels = lockers.clone();
        if right {
            panels.push(door.clone());
        }
        let outline = l.side(y0, &arches, close);
        if close {
            let mut holes = panels.clone();
            if !right {
                holes.push(window.clone());
            }
            for q in carve(&outline, &holes) {
                bx.banded(&bx.side, &mut o.body, &q, &bands, hem);
            }
            for p in &panels {
                let own: Vec<Vec<Pt>> = if right && std::ptr::eq(p, panels.last().unwrap()) { vec![window.clone()] } else { vec![] };
                for q in carve(p, &own) {
                    bx.banded(&bx.side, &mut o.body, &q, &bands, hem);
                }
            }
            let window = Window { ring: window, dark: 0.80, print: 0.03 };
            bx.pane(&bx.side, &mut o, &window);
            let wall: Vec<Pt> = l.side(y0, &[], false).into_iter().map(|p| Pt { q: Vec2::new(p.q.x, p.q.y.max(ROOM - 0.05)), hem: false }).collect();
            bx.lining(&bx.side, &mut o.body, &wall, &[window], 1.45, room_wall(), room_wall());
            for p in &lockers {
                let x = p.iter().map(|q| q.q.x).fold(f32::MIN, f32::max) - 0.13;
                handle_bar(&bx.side, &mut o.body, Vec2::new(x, 1.30), 0.055, plastic(1.0));
            }
            if right {
                handle_bar(&bx.side, &mut o.body, Vec2::new(cr - 1.13, 1.30), 0.07, plastic(1.0));
            }
        } else {
            bx.banded(&bx.side, &mut o.body, &outline, &bands, None);
            bx.side.panel(&mut o.body, &dense(&window, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
            for p in &panels {
                bx.side.band(&mut o.body, &dense(p, bx.seg), 0.012, GAP, 0.003);
            }
        }
        super::cab::well(&bx, &mut o.body, arches[0]);
        rail(&bx.side, &mut o.body, &arch_line(arches[0], y0, 0.020, close), 0.050, -0.010, 0.022, plastic(1.0));
        // The pulse along the band.
        let beat = [(0.0f32, 0.0f32), (0.22, 0.0), (0.27, 0.045), (0.32, 0.0), (0.37, -0.035), (0.44, 0.115), (0.52, -0.085), (0.58, 0.0), (0.66, 0.03), (0.74, 0.0), (1.0, 0.0)];
        let (a, z) = (rx + 0.95, cr - 1.45);
        let turns = 3;
        let pulse: Vec<Vec2> = (0..turns).flat_map(|k| beat.iter().map(move |v| Vec2::new(lerp(a, z, (k as f32 + v.0) / turns as f32), 1.27 + v.1))).collect();
        rail(&bx.side, &mut o.body, &pulse, 0.020, -0.002, 0.0022, white);
        if right {
            o.once(b);
        } else {
            for (to, from) in [(&mut b.body, &o.body), (&mut b.lights, &o.lights), (&mut b.glass, &o.glass)] {
                mirrored(to, from);
            }
        }
    }
    // ── the back: two doors with windows, lamps up the corners, a step ──
    let (mut o, mut one) = (Out::default(), Out::default());
    let end = l.end(y0, false);
    let zw = l.back_side();
    let zl = zw - 0.13;
    let lamp = rect((zl + 0.014, zw - 0.004), (0.80, 1.36), 0.02);
    let (d0, d1) = (0.66, 2.52);
    let win = rect((0.08, zl - 0.09), (1.62, 2.34), 0.05);
    if close {
        let mut leaf = rounded(&[pt(0.0, d0), pt(zl, d0), pt(zl, d1), pt(0.0, d1)], &[0.0, 0.03, 0.03, 0.0]);
        leaf.iter_mut().for_each(|p| p.hem = true);
        for q in carve(&leaf, &[win.clone()]) {
            bx.banded(&bx.back, &mut o.body, &q, &bands, hem);
        }
        let win = Window { ring: win, dark: 0.80, print: 0.03 };
        bx.pane(&bx.back, &mut o, &win);
        for q in carve(&notched(&end, &[&leaf]), &[lamp.clone()]) {
            bx.banded(&bx.back, &mut o.body, &q, &bands, hem);
        }
        for y in [0.90, 1.55, 2.28] {
            puff(&mut o.body, Vec3::new(rx - 0.010, y, zl - 0.02), ID, Vec3::new(0.014, 0.045, 0.045), 0.008, 1, steel(1.0));
        }
        bx.lining(&bx.back, &mut o.body, &l.end(ROOM - 0.05, false), &[win], 1.45, room_wall(), room_wall());
        room(b, &bx, &mut o);
    } else {
        bx.banded(&bx.back, &mut o.body, &end, &bands, None);
        bx.back.panel(&mut o.body, &dense(&win, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
        rail(&bx.back, &mut o.body, &[Vec2::new(0.0, d0), Vec2::new(0.0, d1)], 0.012, -0.002, 0.002, GAP);
    }
    tail_lamp(close, bx.seg, &bx.back, &mut o, &lamp);
    bx.front.panel(&mut o.body, &dense(&l.end(y0, true), 0.5), white, 0.0, None, false);
    bx.top.panel(&mut o.body, &dense(&l.roof(), 0.5), white, 0.0, None, false);
    bx.bends(&mut o.body, white, white, white, false);
    o.both(b);
    plate(&bx.back, &mut one.body, Vec2::new(0.0, 0.60), true, look);
    let round = if close { 8 } else { 4 };
    for z in [-0.10f32, 0.10] {
        hose(&mut one.body, &[(Vec3::new(rx - 0.005, 1.02, z), 0.012), (Vec3::new(rx - 0.045, 1.04, z), 0.012), (Vec3::new(rx - 0.045, 1.46, z), 0.012), (Vec3::new(rx - 0.005, 1.48, z), 0.012)], round, false, steel(1.0));
    }
    puff(&mut one.body, Vec3::new(rx - 0.06, 0.45, 0.0), ID, Vec3::new(0.11, 0.030, hw - 0.10), 0.015, 1, steel(1.0));
    puff(&mut one.body, Vec3::new(rx - 0.02, 0.36, 0.0), ID, Vec3::new(0.05, 0.075, hw - 0.14), 0.02, 1, plastic(1.0));
    // The words, an air conditioner on the roof.
    for side in [-1.0f32, 1.0] {
        let x = if side > 0.0 { -1.45 } else { -2.05 };
        marks::letters(&mut one.body, Vec3::new(x, if side > 0.0 { 2.12 } else { 2.12 }, side * (hw + 0.002)), Vec3::Z * side, if side > 0.0 { 2.3 } else { 1.9 }, 0.27, "AMBULANCE", red);
    }
    marks::letters(&mut one.body, Vec3::new(rx - 0.002, 2.43, 0.0), -Vec3::X, 0.95, 0.11, "AMBULANCE", red);
    puff(&mut one.body, Vec3::new(-0.7, top + 0.06, 0.0), ID, Vec3::new(0.48, 0.10, 0.55), 0.06, if close { 3 } else { 1 }, paint(mul(WHITE, 0.9)));
    one.once(b);
}

/// The floor of the ambulance's room, over its wheels.
const ROOM: f32 = 0.90;

fn room_wall() -> [f32; 4] {
    part([0.46, 0.47, 0.465], kind::LEATHER, 0.6)
}

/// Behind the ambulance's dark windows: a white room with its stretcher,
/// a bench, cupboards, a seat at the head, light from the ceiling.
fn room(b: &mut B, bx: &Box5, o: &mut Out) {
    let (l, wall) = (bx.l, room_wall());
    let plain = |v: Vec<Pt>| -> Vec<Pt> { v.into_iter().map(|p| Pt { hem: false, ..p }).collect() };
    bx.front.panel(&mut o.body, &dense(&plain(l.end(ROOM - 0.05, true)), 0.5), wall, -super::cab::LINING, None, true);
    bx.top.panel(&mut o.body, &dense(&plain(l.roof()), 0.5), wall, -super::cab::LINING, None, true);
    bx.bends(&mut o.body, wall, wall, wall, true);
    let v = Vec3::new;
    let (x0, x1, zw) = (l.side_back(ROOM) + 0.03, l.side_front(ROOM) - 0.03, bx.s.hw - 0.06);
    let up = Vec3::Y;
    let trim = super::cabin::Trim::of(b.m);
    let m = &mut b.body;
    strip4(m, [(v(x0, ROOM, -zw), up), (v(x1, ROOM, -zw), up), (v(x1, ROOM, zw), up), (v(x0, ROOM, zw), up)], part([0.10, 0.12, 0.14], kind::ROUGH, 0.5));
    // The stretcher: a frame on its wheels, the mattress with its raised
    // head, a blanket.
    let (a, z) = (x0 + 0.35, x0 + 2.30);
    let mid = (a + z) * 0.5;
    for s in [-1.0f32, 1.0] {
        hose(m, &[(v(a, ROOM + 0.50, s * 0.26), 0.015), (v(z, ROOM + 0.50, s * 0.26), 0.015)], 6, true, steel(0.7));
        hose(m, &[(v(a + 0.25, ROOM + 0.05, s * 0.24), 0.014), (v(z - 0.35, ROOM + 0.49, s * 0.24), 0.014)], 5, true, steel(0.6));
        hose(m, &[(v(z - 0.25, ROOM + 0.05, s * 0.24), 0.014), (v(a + 0.35, ROOM + 0.49, s * 0.24), 0.014)], 5, true, steel(0.6));
    }
    let sheet = part([0.05, 0.12, 0.24], kind::LEATHER, 0.7);
    puff(m, v(mid - 0.22, ROOM + 0.56, 0.0), ID, v(0.72, 0.045, 0.27), 0.03, 1, sheet);
    puff(m, v(z - 0.30, ROOM + 0.70, 0.0), glam::Quat::from_rotation_z(0.55), v(0.36, 0.045, 0.27), 0.03, 1, sheet);
    puff(m, v(mid - 0.35, ROOM + 0.615, 0.0), ID, v(0.50, 0.020, 0.285), 0.015, 1, part([0.60, 0.42, 0.06], kind::FABRIC, 0.8));
    // The bench along the right, cupboards along the left and over both.
    puff(m, v(x0 + 1.10, ROOM + 0.22, zw - 0.24), ID, v(0.90, 0.22, 0.22), 0.03, 1, wall);
    puff(m, v(x0 + 1.10, ROOM + 0.47, zw - 0.24), ID, v(0.90, 0.035, 0.22), 0.03, 1, sheet);
    let locker = part([0.38, 0.40, 0.41], kind::LEATHER, 0.65);
    for (x, h, y, side) in [(x1 - 0.50, 0.42, ROOM + 0.42, -1.0f32), (x0 + 0.95, 0.85, ROOM + 0.42, -1.0), (x0 + 0.95, 0.85, 2.44, -1.0), (x0 + 1.10, 0.95, 2.44, 1.0)] {
        puff(m, v(x, y, side * (zw - 0.19)), ID, v(h, if y > 2.0 { 0.20 } else { 0.42 }, 0.18), 0.015, 1, locker);
    }
    // The crew's seat at the head, facing back.
    super::cabin::seat(m, v(x1 - 0.42, ROOM + 0.42, 0.18), 0.46, 0.12, &trim, true);
    for s in [-0.42f32, 0.42] {
        puff(m, v((x0 + x1) * 0.5, 2.70, s), ID, v((x1 - x0) * 0.5 - 0.35, 0.09, 0.09), 0.02, 1, wall);
        let q = |x: f32, dz: f32| (v(x, 2.606, s + dz), -up);
        strip4(&mut b.lights, [q(x0 + 0.4, -0.06), q(x1 - 0.4, -0.06), q(x1 - 0.4, 0.06), q(x0 + 0.4, 0.06)], c4([0.62, 0.65, 0.62]));
    }
}

/// The fire engine under its ladder (the ladder itself is the renderer's:
/// it moves).
pub(super) fn fire_engine(b: &mut B) {
    let (fx, rx, hw) = (ENGINE * 0.5, -ENGINE * 0.5, ENGINE_HW);
    let cr = fx - 3.05;
    let r = 0.5;
    let (af, ar) = (fx - 1.35, rx + 3.65);
    let red = [0.46, 0.018, 0.013];
    let shape = CabShape {
        // A crew cab: a second pair of doors behind the first.
        crew: Some((cr + 0.16, fx - 1.60)),
        hatch: None,
        ..CabShape::heavy(fx, cr, hw - 0.02, 0.58, ENGINE_CAB, (af, r))
    };
    truck_cab(b, &shape, red);
    let (x1, y0, top) = (cr - 0.07, 0.56, ENGINE_DECK);
    if b.near.is_none() {
        b.ext(&[(rx, y0), (x1, y0), (x1, top), (rx, top)], hw, red);
    }
    b.axle(af, hw, r, 0.3);
    b.axle(ar, hw, r, 0.3);
    dark_lamps(b, Service::Fire);
    // The lockers' shutters: ahead of the rear wheel, over it, behind it.
    let bays: [(f32, f32, f32); 5] = [(x1 - 1.14, x1 - 0.12, 0.74), (ar + 0.70, x1 - 1.26, 0.74), (ar - 0.60, ar + 0.60, 1.26), (ar - 1.90, ar - 0.70, 0.74), (rx + 0.13, ar - 2.02, 0.74)];
    let lid = 2.38;
    let slat = part([0.50, 0.505, 0.515], kind::ALLOY, 1.0);
    // One more behind; under it the stripes.
    const GATE: (f32, f32) = (0.98, 2.30);
    marks::chevrons(b, rx - 0.004, 0.83, 1.28, 0.24, [0.50, 0.03, 0.02], LIME);
    let Some(d) = b.near else {
        for s in [-1.0f32, 1.0] {
            for (a, z, lo) in bays {
                b.body.decal(Vec3::new((a + z) * 0.5, (lo + lid) * 0.5, s * (hw + 0.012)), Vec3::X, Vec3::Y, z - a, lid - lo, Vec3::Z * s, slat);
            }
            // Boxes for hoses on the steel deck, beside the ladder.
            b.body.boxed(Vec3::new(x1 - 1.05, top + 0.11, s * 0.86), Vec3::new(1.44, 0.22, 0.48), 0.0, steel(1.0));
        }
        b.back(rx, GATE, 0.0, 1.24, slat);
        b.body.decal(Vec3::new((rx + x1) * 0.5, top + 0.012, 0.0), Vec3::X, Vec3::Z, x1 - rx - 0.09, hw * 2.0 - 0.09, Vec3::Y, steel(1.0));
        for (x0, x1) in [(rx + 0.2, ar - 0.58), (ar + 0.58, af - 0.58), (af + 0.58, fx - 0.2)] {
            b.sides((x0 + x1) * 0.5, 0.64, hw, x1 - x0, 0.07, LIME);
        }
        b.lamps(rx, 0.95, hw - 0.16, 0.16, 0.40, -1.0, TAIL);
        return;
    };
    heavy::chassis(b, heavy::Ahead::Axle(af), &[ar], r, hw - 0.05, None);
    let close = d.close();
    let s = Shell::boxed((rx, x1), (y0, top), hw, 0.045);
    let l = Lines::of(&s, close);
    let dist = |q: Vec3| s.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::with_step(&s, &l, &skin, close, if close { 0.45 } else { 0.9 });
    let c = paint(red);
    let bands = [(0.60, c), (0.68, paint(LIME)), (f32::MAX, c)];
    let arches = [(ar, r + 0.012, r + 0.075)];
    let mut o = Out::default();
    let outline = l.side(y0, &arches, close);
    let rings: Vec<Vec<Pt>> = bays.iter().map(|&(a, z, lo)| rect((a, z), (lo, lid), 0.025)).collect();
    for q in if close { carve(&outline, &rings) } else { vec![outline.clone()] } {
        bx.banded(&bx.side, &mut o.body, &q, &bands, close.then_some(Hem::lip(0.005, 0.020, None)));
    }
    for (i, (&(a, z, lo), ring)) in bays.iter().zip(&rings).enumerate() {
        let ring = dense(ring, bx.seg);
        if !close {
            bx.side.panel(&mut o.body, &ring, slat, 0.004, None, false);
            continue;
        }
        walls(&bx.side, &mut o.body, &ring, 0.004, 0.045, steel(0.8));
        // The pump's panel stands open behind the cab, on either side.
        if i == 0 {
            pump(&bx, &mut o, (a, z), (lo, lid));
            continue;
        }
        let n = ((lid - lo) / 0.085).round() as usize;
        for k in 0..n {
            let y = lerp(lo, lid, (k as f32 + 0.5) / n as f32);
            rail(&bx.side, &mut o.body, &[Vec2::new(a, y), Vec2::new(z, y)], (lid - lo) / n as f32 - 0.003, -0.036, -0.024, slat);
        }
        bx.side.panel(&mut o.body, &ring, part(UNDER, kind::ROUGH, 0.3), -0.035, None, false);
        rail(&bx.side, &mut o.body, &[Vec2::new(a + 0.01, lo + 0.045), Vec2::new(z - 0.01, lo + 0.045)], 0.070, -0.030, -0.008, steel(1.0));
        rail(&bx.side, &mut o.body, &[Vec2::new((a + z) * 0.5 - 0.16, lo + 0.05), Vec2::new((a + z) * 0.5 + 0.16, lo + 0.05)], 0.022, -0.010, 0.012, plastic(1.0));
    }
    super::cab::well(&bx, &mut o.body, arches[0]);
    rail(&bx.side, &mut o.body, &arch_line(arches[0], y0, 0.020, close), 0.050, -0.010, 0.022, steel(1.0));
    // A lamp rail under the roof's edge.
    let run: Vec<Vec2> = lines(rx + 0.2, x1 - 0.1, 0.8).into_iter().map(|x| Vec2::new(x, 2.44)).collect();
    rail(&bx.side, &mut o.body, &run, 0.030, -0.002, 0.026, plastic(1.0));
    o.both(b);
    // ── the back, the ends, the deck ──
    let (mut o, mut one) = (Out::default(), Out::default());
    let zw = l.back_side();
    let lamp = rect((zw - 0.17, zw - 0.03), (0.78, 1.20), 0.02);
    let gate = half_rect(0.62, 0.62, GATE, 0.03);
    let end = l.end(y0, false);
    for q in if close { carve(&notched(&end, &[&gate]), &[lamp.clone()]) } else { vec![end.clone()] } {
        bx.back.panel(&mut o.body, &dense(&q, bx.seg), c, 0.0, close.then_some(Hem::lip(0.005, 0.020, None)), false);
    }
    let gate = dense(&gate, bx.seg);
    let deep = if close { -0.035 } else { 0.004 };
    bx.back.panel(&mut o.body, &gate, slat, deep, None, false);
    if close {
        walls(&bx.back, &mut o.body, &gate, 0.0, 0.04, steel(0.8));
        let n = 15;
        for k in 0..n {
            let y = lerp(GATE.0, GATE.1, (k as f32 + 0.5) / n as f32);
            rail(&bx.back, &mut o.body, &[Vec2::new(0.0, y), Vec2::new(0.62, y)], (GATE.1 - GATE.0) / n as f32 - 0.003, -0.034, -0.022, slat);
        }
    }
    tail_lamp(close, bx.seg, &bx.back, &mut o, &lamp);
    bx.front.panel(&mut o.body, &dense(&l.end(y0, true), 0.5), c, 0.0, None, false);
    bx.top.panel(&mut o.body, &dense(&l.roof(), 0.5), steel(1.0), 0.0, None, false);
    bx.bends(&mut o.body, c, c, c, false);
    // A rail around the deck, boxes for hoses beside the ladder.
    let round = if close { 9 } else { 4 };
    let (zr, yr) = (hw - 0.10, top + 0.20);
    hose(&mut o.body, &[(Vec3::new(x1 - 0.12, top, zr), 0.018), (Vec3::new(x1 - 0.18, yr, zr), 0.018), (Vec3::new(rx + 0.18, yr, zr), 0.018), (Vec3::new(rx + 0.12, top, zr), 0.018)], round, false, steel(1.0));
    for x in lines(rx + 0.9, x1 - 0.8, 1.1) {
        hose(&mut o.body, &[(Vec3::new(x, top, zr), 0.014), (Vec3::new(x, yr, zr), 0.014)], round, false, steel(1.0));
    }
    puff(&mut o.body, Vec3::new(x1 - 1.05, top + 0.11, 0.86), ID, Vec3::new(0.72, 0.11, 0.24), 0.02, 1, steel(1.0));
    // The ways up: steps on either side of the back.
    for z in [0.98f32, 0.70] {
        hose(&mut o.body, &[(Vec3::new(rx - 0.05, 0.62, z), 0.015), (Vec3::new(rx - 0.05, top + 0.18, z), 0.015), (Vec3::new(rx + 0.22, top + 0.20, z), 0.015)], round, false, steel(1.0));
    }
    for i in 0..7 {
        let y = 0.78 + i as f32 * 0.29;
        hose(&mut o.body, &[(Vec3::new(rx - 0.05, y, 0.98), 0.013), (Vec3::new(rx - 0.05, y, 0.70), 0.013)], round, false, steel(1.0));
    }
    // The rest its ladder lies on behind the cab.
    puff(&mut o.body, Vec3::new(x1 - 0.20, top + 0.09, 0.46), ID, Vec3::new(0.035, 0.095, 0.035), 0.008, 1, steel(1.0));
    puff(&mut o.body, Vec3::new(x1 - 0.20, top + 0.20, 0.25), ID, Vec3::new(0.05, 0.022, 0.27), 0.008, 1, plastic(1.0));
    o.both(b);
    plate(&bx.back, &mut one.body, Vec2::new(0.0, 0.76), true, 5);
    puff(&mut one.body, Vec3::new(rx - 0.07, 0.48, 0.0), ID, Vec3::new(0.12, 0.028, hw - 0.06), 0.014, 1, steel(1.0));
    puff(&mut one.body, Vec3::new(rx - 0.02, 0.38, 0.0), ID, Vec3::new(0.05, 0.085, hw - 0.10), 0.02, 1, plastic(1.0));
    let gold = [0.62, 0.42, 0.10];
    for side in [-1.0f32, 1.0] {
        marks::letters(&mut one.body, Vec3::new((rx + x1) * 0.5, 2.61, side * (hw + 0.002)), Vec3::Z * side, 4.6, 0.20, "CITY FIRE DEPARTMENT", gold);
        marks::letters(&mut one.body, Vec3::new(fx - 0.82, 1.50, side * (hw - 0.02 + 0.002)), Vec3::Z * side, 0.62, 0.20, "FIRE", gold);
    }
    marks::letters(&mut one.body, Vec3::new(rx - 0.002, 2.52, 0.0), -Vec3::X, 1.2, 0.17, "LADDER 7", gold);
    one.once(b);
}

/// The pump's panel: gauges, valves, outlets with their caps.
fn pump(bx: &Box5, o: &mut Out, x: (f32, f32), y: (f32, f32)) {
    let ((a, z), (lo, hi)) = (x, y);
    let sheet = &bx.side;
    let ring = dense(&rect((a, z), (lo, hi), 0.025), bx.seg);
    sheet.panel(&mut o.body, &ring, steel(0.85), -0.040, None, false);
    let at = |u: f32, v: f32| sheet.at(Vec2::new(lerp(a, z, u), lerp(lo, hi, v)));
    for (i, (u, v)) in [(0.18, 0.86), (0.40, 0.86), (0.62, 0.86), (0.84, 0.86), (0.29, 0.70), (0.51, 0.70), (0.73, 0.70)].into_iter().enumerate() {
        let (p, n) = at(u, v);
        let r = if i < 4 { 0.062 } else { 0.048 };
        turned(&mut o.body, p - n * 0.040, n, &[(0.0, r + 0.010, true), (0.022, r + 0.008, true), (0.022, r, true), (0.014, r, true), (0.014, 0.0, false)], 18, part([0.60, 0.61, 0.62], kind::CHROME, 0.9));
        turned(&mut o.body, p - n * 0.0255, n, &[(0.0, r - 0.001, true), (0.0, 0.0, false)], 18, part([0.70, 0.70, 0.68], kind::ROUGH, 0.9));
        // The needle.
        let t = i as f32 * 1.7;
        let tip = p - n * 0.024 + Vec3::new(t.cos(), t.sin(), 0.0) * r * 0.75;
        hose(&mut o.body, &[(p - n * 0.024, 0.003), (tip, 0.0015)], 4, true, part([0.5, 0.02, 0.02], kind::ROUGH, 1.0));
    }
    for (u, v) in [(0.2, 0.42), (0.5, 0.42), (0.8, 0.42), (0.2, 0.16), (0.5, 0.16), (0.8, 0.16)] {
        let (p, n) = at(u, v);
        let r = if v < 0.3 { 0.075 } else { 0.050 };
        turned(&mut o.body, p - n * 0.040, n, &[(0.0, r + 0.02, true), (0.012, r + 0.02, true), (0.014, r, true), (0.075, r, true), (0.078, r + 0.012, true), (0.110, r + 0.012, true), (0.112, 0.0, false)], 16, if v < 0.3 { part([0.45, 0.03, 0.02], kind::GLOSS_BLACK, 0.9) } else { part([0.60, 0.61, 0.62], kind::CHROME, 0.9) });
    }
    for u in [0.12f32, 0.34, 0.56, 0.78] {
        let (p, n) = at(u + 0.03, 0.57);
        hose(&mut o.body, &[(p - n * 0.04, 0.008), (p + n * 0.03, 0.008)], 6, false, steel(1.0));
        puff(&mut o.body, p + n * 0.035, ID, Vec3::splat(0.018), 0.016, 1, part([0.02, 0.02, 0.022], kind::GLOSS_BLACK, 1.0));
    }
}

/// What makes a sedan a police car from afar: white doors, its light bar.
pub(super) fn police_far(b: &mut B) {
    let CarDims { sill, belt, hw, .. } = CarDims::of(b.m);
    b.sides(-0.10, (sill + belt) * 0.5 + 0.02, hw, 2.05, belt - sill - 0.10, WHITE);
    dark_lamps(b, Service::Police);
}

/// Its marks near: the word along the doors, a star on the fender, the bar
/// on the roof, a push bar, the lamp by the driver's mirror, antennas.
pub(super) fn police_marks(b: &mut B, k: &mut super::coach::Kit, doors: super::coach::Doors) {
    let f = k.f;
    let CarDims { fx, rx, belt, sill, .. } = f.d;
    let ink = part([0.015, 0.015, 0.017], kind::GLOSS_BLACK, 1.0);
    let y = lerp(sill, belt, 0.60);
    let xm = (doors.fd + doors.rd.min(doors.bp)) * 0.5;
    for s in [-1.0f32, 1.0] {
        let mut flat = MeshData::default();
        crate::logo::sign_line(&mut flat, Vec3::new(xm, y, 0.0), Vec3::X * s, Vec3::Z * s, 1.45, 0.21, None, "POLICE", &crate::logo::Paint { brand: CHROME, deep: CHROME, accent: CHROME, light: CHROME, dark: CHROME }, crate::logo::Ink::Brand);
        flat.colors.iter_mut().for_each(|c| *c = ink);
        super::kit::press(&mut b.body, flat, s, 0.0012, |q| k.wrap.at(Vec2::new(k.g.along(q.x), q.y)));
        // A gold star with five points on the fender.
        let at = Vec2::new(doors.fd + 0.17, lerp(sill, belt, 0.80));
        let gold = part([0.55, 0.36, 0.08], kind::CHROME, 1.0);
        let mut star = MeshData::default();
        for i in 0..10 {
            let p = |i: usize| {
                let t = std::f32::consts::FRAC_PI_2 + i as f32 / 10.0 * std::f32::consts::TAU;
                at + Vec2::new(t.cos(), t.sin()) * if i % 2 == 0 { 0.085 } else { 0.036 }
            };
            let base = star.positions.len() as u32;
            for q in [at, p(i), p(i + 1)] {
                push(&mut star, Vec3::new(q.x, q.y, 0.0), Vec3::Z * s, gold);
            }
            star.indices.extend_from_slice(&if s > 0.0 { [base, base + 1, base + 2] } else { [base, base + 2, base + 1] });
        }
        super::kit::press(&mut b.body, star, s, 0.0016, |q| k.wrap.at(Vec2::new(k.g.along(q.x), q.y)));
    }
    dark_lamps(b, Service::Police);
    // ── the push bar ──
    let round = if k.close { 9 } else { 5 };
    let steel = part([0.030, 0.030, 0.033], kind::TRIM, 1.0);
    let x = fx + 0.055;
    for z in [-0.27f32, 0.27] {
        hose(&mut k.whole, &[(Vec3::new(fx - 0.10, 0.34, z), 0.020), (Vec3::new(x, 0.36, z), 0.020), (Vec3::new(x + 0.012, 0.56, z), 0.020), (Vec3::new(x - 0.035, 0.70, z), 0.020)], round, true, steel);
    }
    for (y, off) in [(0.44, 0.012), (0.62, 0.0)] {
        hose(&mut k.whole, &[(Vec3::new(x - 0.05, y, -0.47), 0.018), (Vec3::new(x + off, y, -0.38), 0.018), (Vec3::new(x + off, y, 0.38), 0.018), (Vec3::new(x - 0.05, y, 0.47), 0.018)], round, true, steel);
    }
    // ── two antennas on the trunk lid ──
    if k.close {
        for z in [-0.42f32, 0.36] {
            let at = k.top.at(Vec2::new(rx + 0.36, z.abs())).0;
            hose(&mut k.whole, &[(Vec3::new(at.x, at.y, z), 0.014), (Vec3::new(at.x, at.y + 0.04, z), 0.006), (Vec3::new(at.x - 0.03, at.y + 0.55, z), 0.0022)], 5, true, steel);
        }
    }
}
