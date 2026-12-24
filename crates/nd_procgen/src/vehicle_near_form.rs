//! [r45-cars] The shape of a car: two solids, the lower body and the
//! greenhouse on it, from the shared dimensions ([`CarDims`]) and the
//! design the variant wears.
//!
//! The lower body is a side (with its shoulder crease, the tuck under it
//! and the swell over the wheels), a top (hood and trunk lid), a nose and a
//! tail, their edges rounded; the greenhouse is the leaning side glass, the
//! roof, the windshield and the back glass. The curves the panels are cut
//! along (where one face turns into the next) come from the same functions.

use super::near::*;
use super::skin::*;
use super::*;

/// The edge between two faces lies this share of its radius inside both.
const EDGE: f32 = 0.293;

/// A car's shape.
#[derive(Clone)]
pub(super) struct Form {
    pub d: CarDims,
    /// Which of the front and back designs it wears.
    pub face: u8,
    pub tail_no: u8,
    /// The top of the lower body along the middle: hood, sill height
    /// through the cabin, trunk lid.
    pub top: Curve,
    /// The bottom of the window openings.
    pub belt: Curve,
    /// The bottom edge.
    pub sill: Curve,
    /// The half width along the car (of `hw`).
    plan: Curve,
    /// The shoulder crease's height, and how strong it is along the car.
    pub crease: Curve,
    crease_k: Curve,
    /// The low crease along the doors.
    pub low_line: Curve,
    /// How far the nose and the tail lean back by height.
    nose: Curve,
    tail: Curve,
    /// How far the nose's and the tail's corners fall back.
    nose_bow: f32,
    tail_bow: f32,
    /// Radius of the top edge along the car.
    edge: Curve,
    /// Raised middle of the hood, and how far hood and trunk lid fall off
    /// toward the sides (not at all along the cabin).
    bulge: f32,
    crown: Curve,
    /// Wheel arches: the opening's radius and how far the metal swells.
    pub arch: f32,
    flare: f32,
    // ── the greenhouse ──
    pub cowl: f32,
    pub roof: Curve,
    /// Windshield and back glass: the angle from level, and their bow.
    pub rake_f: f32,
    pub rake_r: f32,
    bow_f: f32,
    bow_r: f32,
    /// The side glass leans in by this much a meter.
    lean: f32,
    /// How far the side glass stands in from the body at the sill, along
    /// the car (nothing at the C-pillar: it runs into the quarter panel).
    ledge: Curve,
    /// Edge radii: windshield to side, roof to side.
    pub post: f32,
    pub rail: f32,
}

impl Form {
    /// Top of the rocker panel at `x`: the doors end over it.
    pub fn rocker(&self, x: f32) -> f32 {
        self.sill.at(x) + if self.d.tall { 0.13 } else { 0.095 }
    }

    pub fn of(m: &VehicleModel) -> Form {
        let d = CarDims::of(m);
        let CarDims { fx, rx, k, tall, sill, belt, hood, roof, cab_f, roof_f, cab_r, roof_r, rear_top: rt, r, .. } = d;
        let h = look_hash(m);
        let (face, tail_no) = ((h % 4) as u8, (h / 4 % 4) as u8);
        let pickup = m.body == BodyType::Pickup;
        let trunk = matches!(m.body, BodyType::Sedan | BodyType::Coupe);
        let coupe = m.body == BodyType::Coupe;
        let cowl = belt + if tall { 0.03 } else { 0.045 };
        let f = face as f32;
        // ── lengthwise lines ──
        // The hood falls faster and faster toward the nose: `hood` high
        // 30 cm behind its front edge, 5.5 cm less at it.
        let (x0, long, fall) = (cab_f + 0.05, fx - cab_f - 0.07, cowl - hood + 0.055);
        let u = 1.0 - 0.28 / long;
        let even = (((cowl - hood - 0.005) / fall - u.powi(3)) / (u - u.powi(3))).clamp(0.1, 0.85);
        let mut top = vec![(cab_f - 0.4, belt + 0.01)];
        top.extend([0.0f32, 0.25, 0.48, 0.68, 0.85, 1.0].map(|u| (x0 + long * u, cowl - fall * (even * u + (1.0 - even) * u.powi(3)))));
        if pickup {
            top.extend([(cab_r + 0.2, belt + 0.02), (cab_r, belt + 0.14), (rx, belt + 0.15)]);
        } else if trunk {
            top.extend([(cab_r + 0.5, belt + 0.04), (cab_r, rt + 0.075), (lerp(cab_r, rx, 0.6), rt + 0.07), (rx + 0.06, rt + 0.055 + if tail_no == 0 { 0.02 } else { 0.0 }), (rx, rt + 0.05)]);
        } else {
            top.extend([(cab_r + 0.6, belt + 0.03), (rx, rt + 0.05)]);
        }
        let wedge = if coupe { 0.05 } else { 0.03 };
        let belt_c = if pickup { vec![(cab_f, belt), (cab_r, belt + 0.02)] } else { vec![(cab_f, belt), (0.0, belt + wedge * 0.45), (cab_r.min(-1.0), belt + wedge + 0.015)] };
        let plan = match m.body {
            BodyType::Coupe => vec![(fx, 0.90), (fx - 0.35, 0.955), (d.ax_f, 0.985), (0.2, 0.955), (d.ax_r + 0.1, 1.0), (rx + 0.35, 0.975), (rx, 0.90)],
            BodyType::Suv | BodyType::Pickup => vec![(fx, 0.94), (fx - 0.35, 0.975), (d.ax_f, 0.99), (0.0, 0.99), (d.ax_r, 0.995), (rx + 0.3, 0.98), (rx, 0.95)],
            _ => vec![(fx, 0.91), (fx - 0.35, 0.96), (d.ax_f, 0.985), (0.0, 0.985), (d.ax_r, 1.0), (rx + 0.35, 0.97), (rx, 0.91)],
        };
        let cy = |t: f32| lerp(sill, belt, t);
        let crease = match face {
            0 => vec![(fx - 0.3, cy(0.76)), (0.0, cy(0.80)), (rx + 0.2, cy(0.90))],
            1 => vec![(fx - 0.3, cy(0.80)), (0.0, cy(0.86)), (rx + 0.2, cy(0.88))],
            2 => vec![(fx - 0.3, cy(0.70)), (d.ax_f, cy(0.76)), (0.0, cy(0.78)), (d.ax_r, cy(0.86)), (rx + 0.2, cy(0.86))],
            _ => vec![(fx - 0.3, cy(0.82)), (0.0, cy(0.82)), (rx + 0.2, cy(0.84))],
        };
        let nose_h = hood - sill;
        let ny = |t: f32| sill + nose_h * t;
        let mut nose = if tall {
            vec![(ny(0.0), 0.10), (ny(0.18), 0.025), (ny(0.45), 0.0), (ny(0.8), 0.012), (ny(1.0), 0.05)]
        } else {
            vec![(ny(0.0), 0.075), (ny(0.12), 0.02), (ny(0.36), 0.0), (ny(0.62), 0.018), (ny(0.88), 0.085 + 0.02 * k), (ny(1.0), 0.15 + 0.03 * k)]
        };
        // (It leans on as it did above the hood's edge, so the metal rolls
        // over there without a break.)
        let [(y0, n0), (y1, n1)] = [nose[nose.len() - 2], nose[nose.len() - 1]];
        nose.push((y1 + 0.10, n1 + (n1 - n0) / (y1 - y0) * 0.10));
        let ty = |t: f32| lerp(sill + 0.04, rt + 0.05, t);
        let tail = if trunk {
            vec![(ty(0.0), 0.10), (ty(0.2), 0.02), (ty(0.42), 0.0), (ty(0.5), 0.012), (ty(0.62), 0.05), (ty(0.85), 0.055), (ty(1.0), 0.02)]
        } else if pickup {
            vec![(ty(0.0), 0.06), (ty(0.2), 0.0), (ty(0.38), 0.0), (ty(0.42), 0.03), (ty(1.0), 0.03)]
        } else {
            vec![(ty(0.0), 0.09), (ty(0.18), 0.015), (ty(0.42), 0.0), (ty(0.55), 0.03), (ty(1.0), 0.055)]
        };
        let ledge = 0.055;
        let side_in = if pickup {
            vec![(cab_f, ledge), (cab_r, ledge)]
        } else if trunk {
            vec![(roof_r - 0.15, ledge), (cab_r + 0.35, ledge * 0.6), (cab_r + 0.05, 0.012), (cab_r - 0.2, 0.03)]
        } else {
            vec![(roof_r + 0.5, ledge), (roof_r + 0.15, 0.02), (cab_r, 0.015)]
        };
        let (sf, sr) = ((roof - 0.02 - cowl) / (cab_f - roof_f), if pickup { 7.0 } else { (roof - 0.03 - rt - 0.05) / (roof_r - cab_r).max(0.02) });
        let lift = if trunk { 0.012 } else { 0.008 };
        let roof_c = vec![(roof_f + 0.25, roof - 0.06), (roof_f, roof - 0.012), (lerp(roof_f, roof_r, 0.35), roof + lift), (lerp(roof_f, roof_r, 0.75), roof - 0.004), (roof_r, roof - if trunk { 0.05 } else { 0.035 }), (roof_r - 0.3, roof - 0.12)];
        Form {
            d,
            face,
            tail_no,
            top: Curve::flowing(&top, 0.24),
            belt: Curve::flowing(&belt_c, 0.4),
            sill: Curve::new(&[(fx, sill + 0.01), (fx - 0.5, sill), (rx + 0.5, sill + 0.005), (rx, sill + 0.05)]),
            plan: Curve::flowing(&plan, 0.3),
            crease: Curve::flowing(&crease, 0.4),
            crease_k: Curve::new(&[(fx - 0.15, 0.0), (fx - 0.5, 0.7), (d.ax_f - 0.3, 1.0), (d.ax_r + 0.2, 1.0), (rx + 0.35, 0.8), (rx + 0.05, 0.3)]),
            low_line: Curve::new(&[(fx, cy(0.2)), (d.ax_f - 0.5, cy(0.22)), (d.ax_r + 0.4, cy(0.33 + 0.03 * f)), (rx, cy(0.4))]),
            nose: Curve::flowing(&nose, 0.09),
            tail: Curve::flowing(&tail, 0.06),
            nose_bow: if tall { 0.16 } else { 0.24 + 0.03 * k },
            tail_bow: if trunk { 0.13 } else { 0.10 },
            edge: Curve::new(&[(fx, 0.05), (fx - 0.4, 0.075), (cab_f, 0.07), (cab_f - 0.4, 0.04), (cab_r.max(rx + 0.6), 0.05), (rx + 0.25, 0.045), (rx, 0.02)]),
            bulge: [0.012, 0.006, 0.018, 0.009][face as usize],
            crown: Curve::flowing(&[(fx, 0.058), (cab_f - 0.10, 0.0), (cab_r + 0.45, 0.0), (rx, if trunk { 0.045 } else { 0.0 })], 0.25),
            arch: r + if tall { 0.075 } else { 0.05 + 0.005 * k },
            flare: if m.tuned { 0.05 } else if coupe { 0.03 } else if tall { 0.022 } else { 0.014 + 0.006 * k },
            cowl,
            roof: Curve::flowing(&roof_c, 0.35),
            rake_f: sf.atan(),
            rake_r: sr.atan(),
            bow_f: 0.17,
            bow_r: if trunk { 0.10 } else { 0.07 },
            lean: if tall { 0.26 } else { 0.40 + 0.04 * k },
            ledge: Curve::new(&side_in),
            post: 0.045,
            rail: if tall { 0.075 } else { 0.085 },
        }
    }

    /// Half the lower body's width at height `y`.
    pub fn half(&self, x: f32, y: f32) -> f32 {
        let CarDims { hw, r, ax_f, ax_r, .. } = self.d;
        let (lo, hi) = (self.sill.at(x), self.belt.at(x));
        let mid = lerp(lo, hi, 0.45);
        let mut w = hw * self.plan.at(x);
        // The tuck under toward the sill, the lean in over the shoulder.
        let under = ((mid - y) / (mid - lo)).clamp(0.0, 1.5);
        w -= 0.030 * under * under;
        let yc = self.crease.at(x);
        let kc = self.crease_k.at(x);
        let over = (y - yc).max(0.0);
        w -= over * (0.10 + 0.22 * kc) + over * over * 0.5;
        // Under the shoulder crease the metal steps in and comes out again.
        let below = (yc - y).max(0.0);
        w -= kc * 0.013 * (1.0 - (-below / 0.028).exp()) * (1.0 - step(0.10, 0.34, below));
        // The low crease: a scoop above it, the sill standing out below.
        let yl = self.low_line.at(x);
        let doors = step(ax_f - 0.35, ax_f - 0.75, x) * step(ax_r + 0.25, ax_r + 0.6, x);
        w += doors * (0.012 * step(yl + 0.05, yl - 0.004, y) - 0.010 * step(yl, yl + 0.06, y) * step(yl + 0.28, yl + 0.08, y));
        // The swell over the wheels.
        for ax in [ax_f, ax_r] {
            let rho = ((x - ax).powi(2) + (y - r).powi(2)).sqrt();
            let near = 1.0 - ((rho - self.arch) / 0.20).clamp(0.0, 1.0);
            w += self.flare * near * near * (3.0 - 2.0 * near) * step(self.belt.at(x) + 0.02, self.belt.at(x) - 0.12, y);
        }
        w
    }

    /// Height of the hood, sills and trunk lid at `(x, z)`.
    pub fn deck(&self, x: f32, z: f32) -> f32 {
        let CarDims { hw, cab_f, .. } = self.d;
        let t = (z.abs() / hw).min(1.1);
        let mut y = self.top.at(x) - self.crown.at(x) * t * t;
        if x > cab_f - 0.1 {
            // The hood's raised middle, running on over the front edge.
            y += self.bulge * step(self.fold(x, 1.0), self.fold(x, 0.0), z.abs());
        }
        y
    }

    /// The fold along the edge of the hood's raised middle, from its upper
    /// edge (`s` 0) to its foot (1): how far out it is at `x`. The grid has
    /// rows along it.
    pub fn fold(&self, x: f32, s: f32) -> f32 {
        let CarDims { fx, hw, cab_f, .. } = self.d;
        hw * lerp(0.60, 0.47, ((x - cab_f) / (fx - cab_f)).clamp(0.0, 1.0)) + 0.034 * s
    }

    fn nose_x(&self, z: f32, y: f32) -> f32 {
        let t = (z.abs() / self.d.hw).min(1.2);
        self.d.fx - self.nose.at(y) - self.nose_bow * t.powf(2.4)
    }

    pub fn tail_x(&self, z: f32, y: f32) -> f32 {
        let t = (z.abs() / self.d.hw).min(1.2);
        self.d.rx + self.tail.at(y) + self.tail_bow * t.powf(2.6)
    }

    /// How far outside the lower body `p` is.
    pub fn low(&self, p: Vec3) -> f32 {
        let z = p.z.abs();
        let side = z - self.half(p.x, p.y);
        let a = rmax(side, p.x - self.nose_x(z, p.y), 0.13);
        let a = rmax(a, self.tail_x(z, p.y) - p.x, 0.09);
        rmax(a, (p.y - self.deck(p.x, z)) * 0.97, self.edge.at(p.x))
    }

    /// Half the greenhouse's width.
    pub fn glass_half(&self, x: f32, y: f32) -> f32 {
        let b = self.belt.at(x);
        let up = (y - b).max(-0.1);
        let base = self.half(x, b) - self.ledge.at(x);
        // Leaning in, a little rounder toward the roof, and drawn in to the
        // front and the back.
        let ends = 0.05 * step(self.d.roof_f, self.d.cab_f + 0.1, x) + 0.03 * step(self.d.roof_r + 0.2, self.d.cab_r - 0.1, x);
        base - self.lean * up - 0.10 * up.max(0.0) * up - ends
    }

    pub fn roof_y(&self, x: f32, z: f32) -> f32 {
        let t = z / (self.d.hw - 0.25);
        self.roof.at(x) - 0.035 * t * t
    }

    pub fn screen_x(&self, y: f32, z: f32) -> f32 {
        let t = z / (self.d.hw - 0.1);
        self.d.cab_f - (y - self.cowl) / self.rake_f.tan() - self.bow_f * t * t
    }

    /// Where the back glass comes up out of the trunk lid, `z` from the
    /// middle.
    pub fn back_foot(&self, z: f32) -> f32 {
        let mut x = self.d.cab_r;
        for _ in 0..8 {
            x = self.back_x(self.deck(x, z), z);
        }
        x
    }

    /// The height the back glass is measured from.
    pub fn back_y(&self) -> f32 {
        self.d.rear_top + 0.05
    }

    pub fn back_x(&self, y: f32, z: f32) -> f32 {
        let t = z / (self.d.hw - 0.1);
        self.d.cab_r + (y - self.back_y()) / self.rake_r.tan() + self.bow_r * t * t
    }

    /// How far outside the greenhouse `p` is.
    pub fn green(&self, p: Vec3) -> f32 {
        let z = p.z.abs();
        let side = (z - self.glass_half(p.x, p.y)) * 0.92;
        let screen = (p.x - self.screen_x(p.y, z)) * self.rake_f.sin();
        let back = (self.back_x(p.y, z) - p.x) * self.rake_r.sin();
        let a = rmax(side, screen, self.post);
        let a = rmax(a, back, 0.055);
        rmax(a, p.y - self.roof_y(p.x, z), self.rail)
    }

    /// Where the side glass turns into the roof at `x`.
    pub fn gutter(&self, x: f32) -> Vec3 {
        let e = self.rail * EDGE;
        let (mut y, mut z) = (self.roof.at(x) - 0.05, self.d.hw * 0.65);
        for _ in 0..6 {
            z = self.glass_half(x, y) - e;
            y = self.roof_y(x, z) - e;
        }
        Vec3::new(x, y, z)
    }

    /// Where the windshield turns into the side at height `y`.
    pub fn a_post(&self, y: f32) -> Vec3 {
        let e = self.post * EDGE;
        let (mut x, mut z) = (self.d.cab_f, self.d.hw * 0.7);
        for _ in 0..6 {
            x = self.screen_x(y, z) - e / self.rake_f.sin();
            z = self.glass_half(x, y) - e;
        }
        Vec3::new(x, y, z)
    }

    /// Where the back glass turns into the side at height `y`.
    pub fn c_post(&self, y: f32) -> Vec3 {
        let e = 0.055 * EDGE;
        let (mut x, mut z) = (self.d.cab_r, self.d.hw * 0.7);
        for _ in 0..6 {
            x = self.back_x(y, z) + e / self.rake_r.sin();
            z = self.glass_half(x, y) - e;
        }
        Vec3::new(x, y, z)
    }

    /// The view unrolled around the body.
    pub fn guide(&self) -> Guide {
        Guide { fx: self.d.fx, rx: self.d.rx, w: self.d.hw, r: 0.42 }
    }
}

/// The unrolled view: `a` runs from the middle of the nose around the right
/// corner, along the side and around the back to the middle of the tail;
/// each point looks straight in at the body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Guide {
    pub fx: f32,
    pub rx: f32,
    pub w: f32,
    pub r: f32,
}

impl Guide {
    fn arc(&self) -> f32 {
        self.r * std::f32::consts::FRAC_PI_2
    }

    /// `a` of a place along the side.
    pub fn along(&self, x: f32) -> f32 {
        self.w - self.r + self.arc() + (self.fx - self.r - x)
    }

    /// `a` of the middle of the tail.
    pub fn end(&self) -> f32 {
        self.along(self.rx + self.r) + self.arc() + self.w - self.r
    }

    /// `a` of a place `z` from the middle on the tail.
    pub fn rear(&self, z: f32) -> f32 {
        self.end() - z
    }

    pub fn ray(&self, q: Vec2) -> (Vec3, Vec3) {
        let (cf, cr, cz) = (self.fx - self.r, self.rx + self.r, self.w - self.r);
        let a = q.x;
        let (p, n) = if a <= cz {
            (Vec2::new(self.fx, a), Vec2::X)
        } else if a <= cz + self.arc() {
            let t = (a - cz) / self.r;
            let n = Vec2::new(t.cos(), t.sin());
            (Vec2::new(cf, cz) + n * self.r, n)
        } else if a <= self.along(cr) {
            (Vec2::new(cf - (a - cz - self.arc()), self.w), Vec2::Y)
        } else if a <= self.along(cr) + self.arc() {
            let t = (a - self.along(cr)) / self.r;
            let n = Vec2::new(-t.sin(), t.cos());
            (Vec2::new(cr, cz) + n * self.r, n)
        } else {
            (Vec2::new(self.rx, self.end() - a), -Vec2::X)
        };
        let o = p + n * 0.25;
        (Vec3::new(o.x, q.y, o.y), Vec3::new(-n.x, 0.0, -n.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Around the body at any height the panels lie on the solid, one place
    /// after the other: no ray slips past or stops short.
    #[test]
    fn the_unrolled_view_lies_on_the_solid_all_the_way_round() {
        for body in [BodyType::Hatchback, BodyType::Sedan, BodyType::Coupe, BodyType::Suv, BodyType::Pickup] {
            for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
                for paint in 0..6 {
                    let m = VehicleModel { body, class, paint, ..Default::default() };
                    let f = Form::of(&m);
                    let low = |p: Vec3| f.low(p);
                    let skin = Skin { d: &low };
                    let g = f.guide();
                    for t in [0.1f32, 0.3, 0.5, 0.7, 0.85] {
                        let mut last: Option<Vec3> = None;
                        for i in 0..=400 {
                            let a = g.end() * i as f32 / 400.0;
                            let x = g.ray(Vec2::new(a, 0.0)).0.x;
                            let y = lerp(f.sill.at(x), f.d.hood.min(f.d.rear_top) - 0.05, t);
                            let (o, d) = g.ray(Vec2::new(a, y));
                            let p = skin.hit(o, d);
                            assert!(low(p).abs() < 1e-3, "{body:?} {class:?} a {a:.3} y {y:.3}: {} off", low(p));
                            if let Some(l) = last {
                                assert!((p - l).length() < 0.05, "{body:?} {class:?} a {a:.3} y {y:.3}: from {l} to {p}");
                            }
                            last = Some(p);
                        }
                    }
                }
            }
        }
    }

    /// No dents in a hood: from the windshield to the nose it only ever
    /// turns down, on both sides of the fold along its raised middle. (The
    /// raised middle used to fade out in front, and every hood had a dimple
    /// there that broke up what it reflected.)
    #[test]
    fn a_hood_bends_one_way_only() {
        for body in [BodyType::Hatchback, BodyType::Sedan, BodyType::Coupe, BodyType::Suv, BodyType::Pickup] {
            for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
                for paint in 0..8 {
                    let f = Form::of(&VehicleModel { body, class, paint, ..Default::default() });
                    let low = |p: Vec3| f.low(p);
                    let skin = Skin { d: &low };
                    for t in [0.0f32, 0.2, 0.4, 0.68, 0.74] {
                        let (mut x, mut most) = (f.d.cab_f + 0.12, f32::MIN);
                        while x < f.d.fx - 0.16 {
                            let n = skin.normal(skin.hit(Vec3::new(x, 1.7, f.d.hw * t), -Vec3::Y));
                            assert!(n.x > most - 0.002, "{body:?} {class:?} paint {paint}: a dent {x:.2} m along the hood, {t} of the half width out ({} after {most})", n.x);
                            most = most.max(n.x);
                            x += 0.02;
                        }
                    }
                }
            }
        }
    }

    /// There is metal over every wheel arch, at least 4 cm of fender
    /// between the opening and the hood, so no wheel stands through it.
    #[test]
    fn the_fenders_stand_over_the_wheel_arches() {
        for body in [BodyType::Hatchback, BodyType::Sedan, BodyType::Coupe, BodyType::Suv, BodyType::Pickup] {
            for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
                for (paint, tuned) in [(0, false), (1, true), (2, false), (3, true)] {
                    let m = VehicleModel { body, class, paint, tuned, ..Default::default() };
                    let f = Form::of(&m);
                    let low = |p: Vec3| f.low(p);
                    let skin = Skin { d: &low };
                    for ax in [f.d.ax_f, f.d.ax_r] {
                        let arch = f.d.r + 0.012 + f.arch;
                        let z = f.half(ax, arch) - 0.06;
                        let top = skin.hit(Vec3::new(ax, 1.6, z), -Vec3::Y).y;
                        assert!(top > arch + 0.04, "{body:?} {class:?} tuned {tuned}: the arch at {ax:.2} is {arch:.3} high, the metal over it {top:.3}");
                    }
                }
            }
        }
    }

    /// `a` of any point near the body: the nearest place on the guide.
    fn along_of(g: &Guide, p: Vec3) -> f32 {
        let z = p.z.abs();
        let (cf, cr, cz) = (g.fx - g.r, g.rx + g.r, g.w - g.r);
        if p.x > cf {
            if z <= cz { z } else { cz + g.r * (z - cz).atan2(p.x - cf) }
        } else if p.x < cr {
            if z <= cz { g.end() - z } else { g.end() - cz - g.r * (z - cz).atan2(cr - p.x) }
        } else {
            g.along(p.x)
        }
    }

    /// The unrolled view is its own inverse and has no jumps.
    #[test]
    fn the_unrolled_view_goes_round_the_body() {
        let g = Guide { fx: 2.3, rx: -2.3, w: 0.9, r: 0.42 };
        let mut last: Option<Vec3> = None;
        for i in 0..=200 {
            let a = g.end() * i as f32 / 200.0;
            let (o, d) = g.ray(Vec2::new(a, 0.5));
            let on = o + d * 0.25;
            assert!((along_of(&g, on) - a).abs() < 2e-3, "{a}: {}", along_of(&g, on));
            if let Some(l) = last {
                assert!((on - l).length() < g.end() / 200.0 * 1.05);
            }
            last = Some(on);
        }
        assert!((g.along(0.0) - along_of(&g, Vec3::new(0.0, 0.5, 0.9))).abs() < 1e-4);
    }
}
