//! [r45-cars] What is behind the glass of the closest models: floor, seats
//! with headrests, dashboard, steering wheel, door panels, pillars and
//! headliner, in a few trims by class; and where people sit in it
//! ([`Seat`]), which the renderer fills.

use super::form::Form;
use super::near::*;
use super::skin::*;
use super::*;
use glam::Quat;

/// A place to sit in a vehicle, in the body's frame (+x forward, -z the
/// driver's side).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// The sitter's hip joint (between the two).
    pub hip: Vec3,
    /// How far the backrest leans back (radians).
    pub recline: f32,
    /// Where the feet rest: how far ahead of the hip, and the floor.
    pub feet: f32,
    pub floor: f32,
    /// Nothing of the sitter may be higher than this.
    pub ceiling: f32,
    /// The steering wheel in front of the driver.
    pub wheel: Option<SteeringWheel>,
    /// Behind the joint of an articulated bus, turning with that half.
    pub aft: bool,
}

/// A steering wheel: its middle, its radius, and how far its face is tilted
/// from upright (radians; a truck's or a bus's lies flatter).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringWheel {
    pub center: Vec3,
    pub radius: f32,
    pub tilt: f32,
}

impl SteeringWheel {
    /// The point of the rim `turn` radians around from its top toward the
    /// right side.
    pub fn rim(&self, turn: f32) -> Vec3 {
        let up = Vec3::new(self.tilt.sin(), self.tilt.cos(), 0.0);
        self.center + (up * turn.cos() + Vec3::Z * turn.sin()) * self.radius
    }
    /// The way its face looks: at the driver.
    pub fn facing(&self) -> Vec3 {
        Vec3::new(-self.tilt.cos(), self.tilt.sin(), 0.0)
    }
}

/// The trim of a cabin.
#[derive(Clone, Copy)]
pub(super) struct Trim {
    pub seat: [f32; 4],
    /// The seats' middle panels.
    pub insert: [f32; 4],
    pub dash: [f32; 4],
    pub panel: [f32; 4],
    pub carpet: [f32; 4],
    pub liner: [f32; 4],
    pub bright: [f32; 4],
    pub black: [f32; 4],
}

impl Trim {
    pub fn of(m: &VehicleModel) -> Trim {
        let h = look_hash(m) / 31;
        let cloth = |c: [f32; 3], ao: f32| part(c, kind::FABRIC, ao);
        let hide = |c: [f32; 3], ao: f32| part(c, kind::LEATHER, ao);
        let work = m.livery != Livery::None;
        let (seat, insert, dash, panel, liner) = match m.class {
            _ if work => (hide([0.030, 0.031, 0.034], 0.8), hide([0.040, 0.041, 0.045], 0.8), [0.040, 0.041, 0.045], [0.065, 0.066, 0.07], [0.34, 0.34, 0.33]),
            VehicleClass::Cheap => {
                let c = [[0.085, 0.088, 0.095], [0.050, 0.062, 0.095], [0.13, 0.105, 0.080]][(h % 3) as usize];
                (cloth(c, 0.8), cloth(mul(c, 1.55), 0.8), [0.048, 0.049, 0.053], [0.085, 0.086, 0.09], [0.36, 0.35, 0.33])
            }
            VehicleClass::Mid => {
                let c = [[0.026, 0.027, 0.030], [0.115, 0.118, 0.125], [0.27, 0.215, 0.150], [0.026, 0.027, 0.030]][(h % 4) as usize];
                (cloth(c, 0.8), cloth(mix(c, [0.2, 0.2, 0.21], 0.3), 0.8), [0.022, 0.022, 0.024], mix(c, [0.03, 0.03, 0.032], 0.5), [0.38, 0.37, 0.35])
            }
            VehicleClass::Expensive => {
                let c = [[0.020, 0.020, 0.022], [0.235, 0.100, 0.042], [0.46, 0.41, 0.34], [0.120, 0.017, 0.016]][(h % 4) as usize];
                (hide(c, 0.85), hide(mul(c, 1.12), 0.85), [0.017, 0.017, 0.019], c, if h % 3 == 0 { [0.03, 0.03, 0.032] } else { [0.36, 0.35, 0.34] })
            }
        };
        Trim {
            seat,
            insert,
            dash: hide(dash, 0.8),
            panel: hide(panel, 0.6),
            carpet: cloth([0.020, 0.020, 0.022], 0.35),
            liner: cloth(liner, 0.55),
            bright: if m.class == VehicleClass::Expensive && h % 2 == 0 { part([0.16, 0.075, 0.030], kind::GLOSS_BLACK, 0.9) } else { part([0.42, 0.43, 0.45], kind::ALLOY, 0.8) },
            black: part([0.014, 0.014, 0.016], kind::TRIM, 0.7),
        }
    }
}

/// The lean of a backrest from upright.
const RECLINE: f32 = 0.40;
/// From the hip joint to the top of the cushion under it.
const SIT: f32 = 0.105;

/// A single seat with its bolsters and headrest for a sitter whose hip is
/// at `hip`; `w` wide.
pub(super) fn seat(m: &mut MeshData, hip: Vec3, w: f32, recline: f32, t: &Trim, headrest: bool) {
    let lean = Quat::from_rotation_z(recline);
    let tip = Quat::from_rotation_z(0.10);
    let top = hip.y - SIT;
    // Cushion: the middle and a bolster on each side.
    let cx = hip.x + 0.15;
    puff(m, Vec3::new(cx, top - 0.075, hip.z), tip, Vec3::new(0.265, 0.080, w * 0.5 - 0.055), 0.045, 2, t.insert);
    for s in [-1.0f32, 1.0] {
        puff(m, Vec3::new(cx - 0.01, top - 0.055, hip.z + s * (w * 0.5 - 0.035)), tip, Vec3::new(0.255, 0.085, 0.050), 0.045, 1, t.seat);
    }
    // Its base down to the rails.
    puff(m, Vec3::new(cx - 0.03, top - 0.20, hip.z), Quat::IDENTITY, Vec3::new(0.21, 0.07, w * 0.5 - 0.05), 0.02, 1, t.black);
    // Backrest, leaning about the hip.
    let at = |up: f32, back: f32, z: f32| hip + lean * Vec3::new(-back, up, 0.0) + Vec3::Z * z;
    puff(m, at(0.265, 0.178, 0.0), lean, Vec3::new(0.062, 0.335, w * 0.5 - 0.060), 0.050, 2, t.insert);
    for s in [-1.0f32, 1.0] {
        puff(m, at(0.225, 0.150, s * (w * 0.5 - 0.040)), lean, Vec3::new(0.080, 0.265, 0.048), 0.044, 1, t.seat);
    }
    puff(m, at(0.270, 0.235, 0.0), lean, Vec3::new(0.030, 0.320, w * 0.5 - 0.045), 0.028, 1, t.black);
    if headrest {
        puff(m, at(0.705, 0.165, 0.0), Quat::from_rotation_z(recline * 0.55), Vec3::new(0.048, 0.088, 0.128), 0.044, 2, t.seat);
        for s in [-1.0f32, 1.0] {
            hose(m, &[(at(0.56, 0.175, s * 0.06), 0.007), (at(0.66, 0.172, s * 0.06), 0.007)], 5, false, t.bright);
        }
    }
}

/// A steering wheel: rim, hub with an airbag cover, spokes, the column.
pub(super) fn steering(m: &mut MeshData, w: &SteeringWheel, dash_x: f32, t: &Trim) {
    let n = 22;
    let ring: Vec<(Vec3, f32)> = (0..=n).map(|i| (w.rim(i as f32 / n as f32 * std::f32::consts::TAU), 0.0145)).collect();
    hose(m, &ring, 6, false, part([0.016, 0.016, 0.018], kind::LEATHER, 0.9));
    let face = w.facing();
    let hub = w.center - face * 0.030;
    let rot = Quat::from_rotation_z(w.tilt * -1.0);
    puff(m, hub, rot, Vec3::new(0.026, 0.060, 0.078), 0.024, 1, t.dash);
    for turn in [std::f32::consts::FRAC_PI_2, -std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
        let e = w.rim(turn);
        hose(m, &[(hub, 0.017), (hub.lerp(e, 0.55) - face * 0.004, 0.012), (e, 0.011)], 5, false, t.bright);
    }
    let foot = Vec3::new(dash_x + 0.05, w.center.y - (dash_x + 0.05 - w.center.x) * 0.45, w.center.z);
    hose(m, &[(hub, 0.045), (foot, 0.05)], 8, true, t.black);
    // Stalks.
    for s in [-1.0f32, 1.0] {
        hose(m, &[(hub - face * 0.03, 0.007), (hub - face * 0.03 + Vec3::new(0.0, 0.015, s * 0.145), 0.006)], 4, true, t.black);
    }
}

/// Where the front and rear sitters of a car sit.
pub(super) fn seats(f: &Form, m: &VehicleModel, doors: super::coach::Doors) -> Vec<Seat> {
    let d = &f.d;
    let coupe = m.body == BodyType::Coupe;
    let floor = floor(f);
    let recline = if d.tall { RECLINE - 0.08 } else if coupe { RECLINE + 0.10 } else { RECLINE };
    // Under the lining over a head at `x`, on the side the roof turns down.
    let ceiling = |x: f32| -> f32 {
        [-0.10f32, 0.0, 0.10]
            .map(|dx| {
                let (x, z) = (x + dx, d.hw * 0.41 + 0.05);
                let mut y = f.roof_y(x, z) - 0.03;
                while f.green(Vec3::new(x, y, z)) > -0.035 && y > 1.0 {
                    y -= 0.004;
                }
                y
            })
            .into_iter()
            .fold(f32::MAX, f32::min)
    };
    let hy = if d.tall { floor + 0.36 } else if coupe { floor + 0.235 } else { floor + 0.285 };
    let hx = if m.body == BodyType::Pickup { d.cab_r + 0.60 } else if doors.two { doors.bp + 0.36 } else { doors.bp + 0.23 };
    let z = d.hw * 0.41;
    let wheel = SteeringWheel { center: Vec3::new(hx + if d.tall { 0.40 } else { 0.43 }, hy + if d.tall { 0.33 } else { 0.30 }, -z), radius: 0.182, tilt: if d.tall { 0.50 } else { 0.40 } };
    let feet = if d.tall { 0.74 } else { 0.82 };
    let mut out = vec![Seat { hip: Vec3::new(hx, hy, -z), recline, feet, floor, ceiling: ceiling(hx - 0.2), wheel: Some(wheel), aft: false }, Seat { hip: Vec3::new(hx, hy, z), recline, feet: feet - 0.05, floor, ceiling: ceiling(hx - 0.2), wheel: None, aft: false }];
    if m.body != BodyType::Pickup {
        // The rear bench, as far back as the roof lets a head go.
        let rx = (hx - if coupe { 0.68 } else { 0.80 }).max(d.roof_r + if coupe { 0.10 } else { 0.16 });
        let ry = hy + if coupe { 0.0 } else { 0.02 };
        for s in [1.0f32, -1.0] {
            out.push(Seat { hip: Vec3::new(rx, ry, s * z * 0.97), recline: recline + 0.06, feet: 0.52, floor, ceiling: ceiling(rx - 0.25) - 0.01, wheel: None, aft: false });
        }
    }
    out
}

/// Height of a car's floor.
fn floor(f: &Form) -> f32 {
    f.sill.at(0.0) + if f.d.tall { 0.10 } else { 0.055 }
}

/// The whole cabin of a car (closest level only), into `b.body`; the
/// lit instruments into `b.lights`. `rear` is its rear wheels' arch: the
/// middle, the radius.
pub(super) fn car(b: &mut B, f: &Form, doors: super::coach::Doors, rear: (Vec2, f32)) {
    let m = *b.m;
    let d = f.d;
    let t = Trim::of(&m);
    let list = seats(f, &m, doors);
    let (front, wheel) = (list[0], list[0].wheel.expect("the driver's seat has a wheel"));
    let fl = floor(f);
    let pickup = m.body == BodyType::Pickup;
    let body = &mut b.body;
    // ── floor and tunnel ──
    let back = if pickup { d.cab_r + 0.06 } else { list.last().map_or(front.hip.x, |s| s.hip.x) - 0.32 };
    let up = Vec3::Y;
    // Out into the door panels, and only as far as the wheel wells beside
    // the feet in front and beside the bench.
    let xk = d.ax_f - f.arch - 0.12;
    let nose = (front.hip.x + front.feet + 0.16).max(xk);
    let zw = d.hw - 0.44;
    let (c, ra) = rear;
    let well = ra * 1.03 + 0.008;
    let xr = c.x + (well * well - (fl - c.y).powi(2)).max(0.0).sqrt();
    for (a, z, open) in [(back, xr, false), (back.max(xr), xk, true), (xk, nose, false)] {
        if z - a < 1e-3 {
            continue;
        }
        for w in lines(a, z, 0.4).windows(2) {
            let p = |x: f32, s: f32| (Vec3::new(x, fl, s * if open { f.half(x, fl) - 0.012 } else { zw }), up);
            strip4(body, [p(w[0], -1.0), p(w[1], -1.0), p(w[1], 1.0), p(w[0], 1.0)], t.carpet);
        }
    }
    // The toe board, rising to the cowl.
    let toe = -Vec3::X * 0.8 + Vec3::Y * 0.6;
    let (y1, xw) = (f.cowl - 0.12, nose + 0.18);
    strip4(body, [(Vec3::new(nose, fl, -zw), toe), (Vec3::new(xw, y1, -zw), toe), (Vec3::new(xw, y1, zw), toe), (Vec3::new(nose, fl, zw), toe)], t.carpet);
    // Beside the feet the wheel wells come in: their walls.
    if xk < xw {
        for s in [-1.0f32, 1.0] {
            let (zo, zt) = (f.half(xk, fl) - 0.012, f.half(xk, y1) - 0.05);
            let q = |x: f32, y: f32, z: f32, n: Vec3| (Vec3::new(x, y, s * z), n);
            strip4(body, [q(xk, fl, zw, -Vec3::X), q(xk, fl, zo, -Vec3::X), q(xk, y1, zt, -Vec3::X), q(xk, y1, zw, -Vec3::X)], t.carpet);
            let inn = Vec3::Z * -s;
            strip4(body, [q(xk, fl, zw, inn), q(xw, fl, zw, inn), q(xw, y1, zw, inn), q(xk, y1, zw, inn)], t.carpet);
        }
    }
    // The console between the seats: tunnel, armrest, shifter.
    let (cx0, cx1) = (front.hip.x - 0.10, wheel.center.x + 0.26);
    puff(body, Vec3::new((cx0 + cx1) * 0.5, fl + 0.13, 0.0), Quat::IDENTITY, Vec3::new((cx1 - cx0) * 0.5, 0.14, 0.095), 0.025, 1, t.dash);
    puff(body, Vec3::new(front.hip.x + 0.06, front.hip.y - 0.005, 0.0), Quat::IDENTITY, Vec3::new(0.16, 0.045, 0.080), 0.025, 1, t.seat);
    hose(body, &[(Vec3::new(front.hip.x + 0.36, fl + 0.25, 0.0), 0.010), (Vec3::new(front.hip.x + 0.34, fl + 0.34, 0.0), 0.018), (Vec3::new(front.hip.x + 0.335, fl + 0.37, 0.0), 0.020)], 6, true, t.black);
    // ── seats ──
    let two = matches!(m.body, BodyType::Coupe);
    for s in &list[..2] {
        seat(body, s.hip, 0.50, s.recline, &t, true);
    }
    if let [_, _, r, _] = list[..] {
        // The bench: two shaped places and the narrow one between them.
        let w = if two { 0.44 } else { 0.50 };
        for s in &list[2..] {
            bench_place(body, s.hip, w, s.recline, &t);
        }
        let gap = (r.hip.z - w * 0.5).max(0.05);
        let mid = Vec3::new(r.hip.x, r.hip.y, 0.0);
        let lean = Quat::from_rotation_z(r.recline);
        puff(body, mid + Vec3::new(0.13, -SIT - 0.07, 0.0), Quat::from_rotation_z(0.1), Vec3::new(0.25, 0.085, gap), 0.03, 1, t.seat);
        puff(body, mid + lean * Vec3::new(-0.165, 0.26, 0.0), lean, Vec3::new(0.065, 0.30, gap), 0.03, 1, t.seat);
    }
    // ── dashboard ──
    dash(body, &mut b.lights, f, &m, &t, front.hip, &wheel);
    steering(body, &wheel, front.hip.x + 0.62, &t);
    // ── the insides of doors, pillars and roof ──
    let mut wells = MeshData::default();
    wheel_box(&mut wells, rear.0, rear.1, fl, (d.hw - super::coach::WELL - 0.006, f.half(rear.0.x, fl + 0.05) - 0.05), true, t.carpet);
    both(&mut b.body, &wells);
    inside(b, f, &t, doors, back, fl, rear);
}

/// One place on a rear bench.
fn bench_place(m: &mut MeshData, hip: Vec3, w: f32, recline: f32, t: &Trim) {
    let lean = Quat::from_rotation_z(recline);
    let at = |up: f32, back: f32| hip + lean * Vec3::new(-back, up, 0.0);
    puff(m, Vec3::new(hip.x + 0.13, hip.y - SIT - 0.075, hip.z), Quat::from_rotation_z(0.10), Vec3::new(0.255, 0.085, w * 0.5), 0.045, 2, t.insert);
    puff(m, at(0.255, 0.170), lean, Vec3::new(0.068, 0.325, w * 0.5), 0.05, 2, t.insert);
    puff(m, at(0.645, 0.165), Quat::from_rotation_z(recline * 0.6), Vec3::new(0.042, 0.075, 0.120), 0.04, 1, t.seat);
}

/// The dashboard: a padded top out to the windshield, its face, the hood
/// over the instruments, a screen, vents and the glove box.
fn dash(m: &mut MeshData, lights: &mut MeshData, f: &Form, model: &VehicleModel, t: &Trim, hip: Vec3, wheel: &SteeringWheel) {
    let d = &f.d;
    let green = |p: Vec3| f.green(p);
    let house = Skin { d: &green };
    let x0 = hip.x + 0.60;
    let top = (f.cowl - 0.015).min(wheel.center.y + 0.16);
    // The section, from the windshield's foot back over the pad and down.
    let sec = |z: f32| -> Vec<(Vec3, Vec3)> {
        let bow = 0.06 * (z / d.hw).powi(2);
        let front = f.screen_x(f.cowl, z) - 0.03;
        let p = [
            Vec2::new(front, f.cowl - 0.035),
            Vec2::new(lerp(x0, front, 0.5), top + 0.006),
            Vec2::new(x0 + 0.05 + bow, top),
            Vec2::new(x0 + 0.012 + bow, top - 0.018),
            Vec2::new(x0 + bow, top - 0.05),
            Vec2::new(x0 + 0.035 + bow, top - 0.17),
            Vec2::new(x0 + 0.06 + bow, top - 0.20),
            Vec2::new(x0 + 0.10 + bow, top - 0.34),
        ];
        (0..p.len())
            .map(|i| {
                let t = (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).normalize_or(Vec2::X);
                let n = Vec2::new(t.y, -t.x);
                let n = if n.y - n.x < 0.0 { -n } else { n };
                // (The pad ends inside the pillars.)
                let side = if i < 4 { house.hit(Vec3::new(p[i].x.min(front - 0.02), p[i].y.max(f.cowl + 0.012), 1.3), -Vec3::Z).z - 0.022 } else { f32::MAX };
                (Vec3::new(p[i].x, p[i].y, z.clamp(-side, side)), Vec3::new(n.x, n.y, 0.0))
            })
            .collect()
    };
    let w = f.half(x0, f.cowl - 0.06) - 0.075;
    let rows: Vec<Vec<(Vec3, Vec3)>> = lines(-w, w, 0.24).into_iter().map(sec).collect();
    // The pad and the face in the dash's color; a bright strip between.
    for r in rows.windows(2) {
        for i in 0..r[0].len() - 1 {
            let c = if i == 5 { t.bright } else if i > 5 { t.panel } else { t.dash };
            strip4(m, [r[0][i], r[0][i + 1], r[1][i + 1], r[1][i]], c);
        }
    }
    // The hood over the instruments, and their lit face.
    let c = wheel.center;
    let hood = Vec3::new(x0 + 0.05, top + 0.012, c.z);
    puff(m, hood, Quat::from_rotation_z(-0.12), Vec3::new(0.095, 0.032, 0.17), 0.028, 1, t.dash);
    let face = Vec3::new(x0 - 0.012, top - 0.062, c.z);
    m.decal(face, Vec3::Z, Vec3::Y, 0.29, 0.085, -Vec3::X, t.black);
    lights.decal(face - Vec3::X * 0.003, Vec3::Z, Vec3::Y, 0.25, 0.055, -Vec3::X, [0.10, 0.16, 0.22, 1.0]);
    // The screen in the middle, turned a little to the driver.
    if model.class != VehicleClass::Cheap {
        let big = model.class == VehicleClass::Expensive;
        let (w, h) = if big { (0.32, 0.17) } else { (0.22, 0.125) };
        let at = Vec3::new(x0 - 0.025, top - if big { 0.03 } else { 0.05 }, 0.0);
        let out = Vec3::new(-1.0, 0.12, -0.12).normalize();
        puff(m, at - out * 0.012, Quat::from_rotation_z(-0.12), Vec3::new(0.011, h * 0.5 + 0.008, w * 0.5 + 0.008), 0.008, 1, t.black);
        lights.decal(at + out * 0.002, Vec3::Z, Vec3::Y, w, h, out, [0.09, 0.14, 0.19, 1.0]);
    }
    // Vents.
    for z in [-0.88f32, -0.18, 0.18, 0.88] {
        let z = z * w;
        m.decal(Vec3::new(x0 + 0.018 + 0.06 * (z / d.hw).powi(2), top - 0.11, z), Vec3::Z, Vec3::Y, 0.13, 0.055, Vec3::new(-1.0, 0.0, 0.0), t.black);
    }
}

/// The inner side of the shell: door panels with an armrest, the pillars,
/// the roof's lining, what is behind the seats, sun visors and mirror.
fn inside(b: &mut B, f: &Form, t: &Trim, doors: super::coach::Doors, back: f32, fl: f32, rear: (Vec2, f32)) {
    let d = f.d;
    let (low, green) = (|p: Vec3| f.low(p), |p: Vec3| f.green(p));
    let (lower, upper) = (Skin { d: &low }, Skin { d: &green });
    let mut half = MeshData::default();
    let pickup = b.m.body == BodyType::Pickup;
    let trunk = matches!(b.m.body, BodyType::Sedan | BodyType::Coupe);
    // Behind the seats: the parcel shelf or the load floor, `end` its rear
    // end (a pickup's cab ends at the wall there).
    let shelf = f.belt.at(back) + if trunk { -0.015 } else { -0.10 };
    let end = if pickup {
        back - 0.02
    } else if trunk {
        d.cab_r + 0.25
    } else {
        f.tail_x(0.0, shelf) + 0.045
    };
    // Door panels.
    let (x0, x1) = (end, d.cab_f + 0.06);
    let belt = |x: f32| f.belt.at(x) + 0.004;
    let side = Sheet::side(&lower, 1.3, lines(x0, x1, 0.22), vec![Box::new(|x: f32| lerp(fl, belt(x), 0.45)), Box::new(|x: f32| belt(x) - 0.13), Box::new(|x: f32| belt(x) - 0.05)]);
    let out = |x0: f32, y0: &dyn Fn(f32) -> f32, x1: f32, y1: &dyn Fn(f32) -> f32| -> Vec<Pt> {
        let xs = lines(x0, x1, 0.25);
        let mut p: Vec<Pt> = xs.iter().map(|&x| open(x, y0(x))).collect();
        p.extend(xs.iter().rev().map(|&x| open(x, y1(x))));
        p
    };
    side.panel(&mut half, &out(back - 0.02, &|_| fl, x1, &|x| belt(x) - 0.12), t.panel, -0.075, None, true);
    let brim = |x: f32| belt(x) - 0.045;
    side.panel(&mut half, &out(x0, &|x| belt(x) - 0.12, x1, &brim), t.dash, -0.075, None, true);
    if !pickup && !trunk {
        // Beside the load floor.
        side.panel(&mut half, &out(x0, &|_| shelf - 0.02, back - 0.01, &|x| (belt(x) - 0.11).max(shelf)), t.panel, -0.075, None, true);
    }
    // How far out a part at `(x, y)` reaches that ends `k` inside the metal,
    // around the corners of the tail as well; and one inside the glass.
    let wide = |x: f32, y: f32, k: f32| lower.hit(Vec3::new(x, y, 1.3), -Vec3::Z).z - k;
    let glazed = |x: f32, y: f32, k: f32| upper.hit(Vec3::new(x, y, 1.3), -Vec3::Z).z - k;
    let (frame, roof, windows) = super::coach::linings(f, b.m);
    // Their top under the windows: up from the panel's edge, and out to the
    // foot of the glass.
    let sill: Vec<Vec<(Vec3, Vec3)>> = lines(windows.0, windows.1 - 0.01, 0.2)
        .into_iter()
        .map(|x| {
            let (p, n) = side.at(Vec2::new(x, brim(x)));
            let y = belt(x) + 0.012;
            let z = glazed(x, y, 0.012);
            vec![(p - n * 0.076, -Vec3::Z), (Vec3::new(x, y - 0.014, z - 0.042), Vec3::new(0.0, 0.7, -0.7)), (Vec3::new(x, y, z - 0.024), Vec3::Y), (Vec3::new(x, y, z), Vec3::Y)]
        })
        .collect();
    grid(&mut half, &sill, t.dash);
    // And beside the windows up behind the pillars' lining.
    let post = |x: f32| {
        let (p, n) = side.at(Vec2::new(x, brim(x)));
        let y = belt(x) + 0.02;
        vec![(p - n * 0.076, -Vec3::Z), (Vec3::new(x, y, glazed(x, y, 0.029)), -Vec3::Z)]
    };
    let ends = (f.c_post(belt(d.cab_r)).x + 0.03, f.a_post(belt(windows.1)).x - 0.03);
    for (a, z) in [(ends.0, windows.0 + 0.01), (windows.1 - 0.02, ends.1)] {
        if z > a {
            grid(&mut half, &lines(a, z, 0.15).into_iter().map(post).collect::<Vec<_>>(), t.dash);
        }
    }
    // Armrests with a pull handle.
    let mut arm = |xa: f32, xb: f32| {
        let xm = (xa + xb) * 0.5;
        let y = belt(xm) - 0.21;
        let z = f.half(xm, y) - 0.095;
        puff(&mut half, Vec3::new(xm, y, z), Quat::IDENTITY, Vec3::new((xb - xa) * 0.5, 0.030, 0.034), 0.024, 1, t.seat);
        hose(&mut half, &[(Vec3::new(xb - 0.06, y + 0.09, z + 0.012), 0.008), (Vec3::new(xb - 0.17, y + 0.09, z + 0.012), 0.008)], 5, true, t.bright);
    };
    arm(doors.bp + 0.14, doors.fd - 0.22);
    if !doors.two {
        arm(doors.rd + 0.16, doors.bp - 0.14);
    }
    // The greenhouse from inside: the frame and the roof.
    let gside = Sheet::side(&upper, 1.3, lines(d.cab_r - 0.1, d.cab_f + 0.1, 0.22), vec![]);
    for p in &frame {
        gside.panel(&mut half, p, t.liner, -0.026, None, true);
    }
    let gtop = Sheet::top(&upper, 2.6, lines(d.roof_r - 0.3, d.roof_f + 0.3, 0.24), flat_rows(vec![0.2, 0.42, 0.58]));
    gtop.panel(&mut half, &roof, t.liner, -0.030, None, true);
    // The wall behind the seats, out into the door panels and down to the
    // box over the wheel; over it the shelf, and at the end of a load floor
    // the tailgate under its glass.
    let top = if pickup { f.back_y() + 0.02 } else { shelf };
    let (c, well) = (rear.0, rear.1 * 1.03 + 0.008);
    let zi = d.hw - super::coach::WELL - 0.006;
    let over = (c.y + (well * well - (back - 0.015 - c.x).powi(2)).max(0.0).sqrt() - 0.01).max(fl);
    let wall = |y: f32, z: f32| (Vec3::new(back - 0.015, y, z), Vec3::X);
    strip4(&mut half, [wall(fl, 0.0), wall(fl, zi), wall(shelf, zi), wall(shelf, 0.0)], t.panel);
    strip4(&mut half, [wall(over, zi), wall(over, wide(back, over, 0.03)), wall(shelf, wide(back, shelf, 0.03)), wall(shelf, zi)], t.panel);
    if pickup {
        // On up to its back window.
        strip4(&mut half, [wall(shelf, 0.0), wall(shelf, wide(back, shelf, 0.03)), wall(top, glazed(back - 0.015, top, 0.025)), wall(top, 0.0)], t.panel);
    }
    if !pickup {
        for w in lines(end, back + 0.08, 0.3).windows(2) {
            // (Under the glass where a low tail makes that come down on it.)
            let p = |x: f32, k: f32| {
                let z = wide(x, shelf - 0.02, 0.03).min(if trunk { glazed(x, shelf + 0.02, 0.02) } else { f32::MAX }) * k;
                let glass = f.back_y() + (x - f.back_x(f.back_y(), z)) * f.rake_r.tan();
                (Vec3::new(x, shelf.min(glass.max(f.deck(x, z)) - 0.03), z), Vec3::Y)
            };
            for (a, c) in [(0.0, 0.5), (0.5, 1.0)] {
                strip4(&mut half, [p(w[0], a), p(w[1], a), p(w[1], c), p(w[0], c)], t.carpet);
            }
        }
        if !trunk {
            // Up to the foot of its glass, and out behind the side's panel
            // and the pillar's lining.
            let c = f.c_post(f.back_y());
            let zs = (wide(c.x + 0.055, shelf, 0.03), c.z - 0.015);
            let rows: Vec<Vec<(Vec3, Vec3)>> = lines(0.0, 1.0, 0.13)
                .into_iter()
                .map(|u| {
                    let z = u * zs.1;
                    let x = f.back_foot(z);
                    let y = f.deck(x, z);
                    let up = (Vec3::X + Vec3::Y).normalize();
                    vec![(Vec3::new(x + 0.056, shelf - 0.02, u * zs.0), Vec3::X), (Vec3::new(x + 0.052, y - 0.012, z), Vec3::X), (Vec3::new(x + 0.036, y + 0.001, z), up), (Vec3::new(x + 0.016, y + 0.004, z), Vec3::Y)]
                })
                .collect();
            grid(&mut half, &rows, t.panel);
        }
    }
    both(&mut b.body, &half);
    // The mirror behind the windshield, and the sun visors.
    let hy = f.roof_y(d.roof_f, 0.0) - 0.150;
    let mx = f.screen_x(hy, 0.0) - 0.11;
    puff(&mut b.body, Vec3::new(mx, hy, 0.0), Quat::from_rotation_y(0.18), Vec3::new(0.012, 0.030, 0.105), 0.010, 1, t.black);
    hose(&mut b.body, &[(Vec3::new(mx + 0.01, hy + 0.02, 0.0), 0.006), (Vec3::new(mx + 0.045, hy + 0.055, 0.0), 0.007)], 4, false, t.black);
    // (These as far down as their outer corners need in a narrow roof.)
    let x = d.roof_f - 0.10;
    let mut y = f.roof_y(x, 0.34) - 0.075;
    while f.green(Vec3::new(x - 0.07, y + 0.022, 0.50)) > -0.030 && y > 1.0 {
        y -= 0.004;
    }
    for s in [-1.0f32, 1.0] {
        puff(&mut b.body, Vec3::new(x, y, s * 0.34), Quat::from_rotation_z(-0.20), Vec3::new(0.075, 0.008, 0.16), 0.007, 1, t.liner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rim's top is its highest point and its right point is on the
    /// car's right; the face looks back and up at the driver.
    #[test]
    fn a_steering_wheel_faces_its_driver() {
        let w = SteeringWheel { center: Vec3::new(0.3, 0.8, -0.36), radius: 0.18, tilt: 0.4 };
        let (top, right) = (w.rim(0.0), w.rim(std::f32::consts::FRAC_PI_2));
        assert!(top.y > w.center.y + 0.16 && top.x > w.center.x);
        assert!((right.z - w.center.z - 0.18).abs() < 1e-5);
        assert!(w.facing().x < 0.0 && w.facing().y > 0.0);
        assert!(w.facing().dot(top - w.center).abs() < 1e-5);
    }
}
