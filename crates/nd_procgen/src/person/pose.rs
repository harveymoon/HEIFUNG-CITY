//! [r45-people] How people hold themselves and move: one place for every
//! pose, worked out from the body's own joints, so a child's feet and a tall
//! man's both meet the ground, the pedals, the wheel.
//!
//! [`bones`] gives each bone's turn and move from where the parts were drawn;
//! the renderer sends them to the vertex shader for the near figures, and
//! [`bake`] poses a mesh for good (far figures, a driver behind glass).
//! Everything is in the figure's space ([`Rig`]).

use super::body::{unpack_aux, Rig};
use crate::people::{Stance, Tilt, BENCH_SEAT};
use crate::MeshData;
use glam::{Mat3, Quat, Vec3};
use nd_people::{bone, point, BONES, PARENT};
use std::f32::consts::{PI, TAU};

/// Bones a figure has room for: the body's, then what turns on a bike, then
/// what hangs around both legs.
pub const SLOTS: usize = 36;
pub const FRONT_WHEEL: usize = BONES;
pub const BACK_WHEEL: usize = BONES + 1;
pub const CRANK: usize = BONES + 2;
/// On foot the same two are what hangs or stands from a hand, upright
/// whatever the hand does: an umbrella from the right, a bag from the left.
pub const UMBRELLA: usize = BONES;
pub const HANDBAG: usize = BONES + 1;
/// [r45-polish] A skirt or a coat below the hips is held off by whichever leg
/// is there: all its width goes ahead with the leading thigh and back with the
/// trailing one, and each side of it out with its own (`Look::hang`).
pub const LEAD: [usize; 2] = [BONES + 3, BONES + 4];
pub const TAIL: [usize; 2] = [BONES + 5, BONES + 6];

/// What someone is doing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Doing {
    /// On their feet: walking as far as [`Act::pace`] says, else standing,
    /// the weight on one leg, looking around.
    #[default]
    Up,
    /// Standing or walking, a phone in the left hand.
    Phone,
    /// Standing and telling someone something.
    Talk,
    /// On a bench or a chair, its seat [`Act::seat`] meters up.
    Bench,
    /// On the ground or a curb, knees up.
    Ground,
    /// Riding a bike, the cranks at [`Act::phase`].
    Ride,
    /// At a steering wheel.
    Drive(Wheel),
    /// In a vehicle's seat, the hands in the lap.
    RideAlong(CarSeat),
    /// On their back on the ground, the feet ahead.
    Lie,
    /// Braced against a hose, both hands on its branch pipe ([`hose`]).
    Hose(Tilt),
    /// Standing, a hand on the levers of a panel before them.
    Panel,
    /// On a seat as on a bench, a hand on the lever to either side of it.
    Levers,
    /// In the water, whose surface is at height 0, head and shoulders out.
    Swim,
    /// Standing with their arms up.
    Cheer,
    /// On one knee over whoever lies before them.
    Kneel,
    /// On a saddle, a leg to either side.
    Astride(Saddle),
    /// Hauling a net in, hand over hand.
    Haul,
}

impl Doing {
    /// On their feet, going or standing: one of these turns into another
    /// without a step.
    pub fn on_foot(self) -> bool {
        matches!(self, Doing::Up | Doing::Phone | Doing::Talk | Doing::Panel | Doing::Cheer)
    }
}

/// A vehicle's seat, in the space of a figure whose hips are at the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarSeat {
    /// Where the heels rest: how far ahead of the hips and how far below.
    pub feet: (f32, f32),
    /// How far its back leans back from upright.
    pub recline: f32,
}

impl Default for CarSeat {
    /// An ordinary car's.
    fn default() -> Self {
        CarSeat { feet: (0.80, -0.26), recline: 0.40 }
    }
}

/// A steering wheel, in the space of a figure whose hips are at the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub center: Vec3,
    pub radius: f32,
    /// How far it leans from upright, its top away from the driver (as
    /// `vehicles::SteeringWheel` does; a bus's is nearly flat).
    pub tilt: f32,
    /// Turned so far, radians (positive to the left).
    pub turn: f32,
    /// The driver's seat, their heels at the pedals.
    pub seat: CarSeat,
}

impl Default for Wheel {
    /// An ordinary car's: hips 0.5 m behind the wheel.
    fn default() -> Self {
        Wheel { center: Vec3::new(0.44, 0.33, 0.0), radius: 0.185, tilt: 0.42, turn: 0.0, seat: CarSeat::default() }
    }
}

impl Wheel {
    /// The point of the rim `t` radians around from its right side to its top.
    fn rim(&self, t: f32) -> Vec3 {
        self.center + Quat::from_rotation_z(-self.tilt) * Vec3::new(0.0, t.sin() * self.radius, t.cos() * self.radius)
    }

    /// Where on the rim a side's hand is (0 the left): a quarter to three,
    /// carried around as it turns.
    fn grip(&self, s: usize) -> f32 {
        (if s == 1 { 0.18 } else { PI - 0.18 }) + self.turn.clamp(-0.9, 0.9)
    }
}

/// What someone rides astride but a bike, in the space of a figure whose hips
/// are at the origin: a jet ski, a motorcycle, a scooter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Saddle {
    /// The right grip: ahead, up, and out from the middle.
    pub grip: Vec3,
    /// The ball of the right foot on its peg or footboard, likewise; and
    /// whether the whole sole lies flat on it.
    pub peg: Vec3,
    pub board: bool,
    /// How far the trunk leans ahead.
    pub lean: f32,
}

impl Default for Saddle {
    /// A jet ski's: the bars well up, the feet in the wells beside the seat.
    fn default() -> Self {
        Saddle { grip: Vec3::new(0.62, 0.12, 0.36), peg: Vec3::new(0.10, -0.39, 0.38), board: false, lean: 0.24 }
    }
}

/// Everything a pose depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Act {
    pub doing: Doing,
    /// 0..1 of a stride (two steps, the left heel down at 0), or of a turn of
    /// the cranks.
    pub phase: f32,
    /// 0 standing to 1 at a full walk.
    pub pace: f32,
    /// Seconds, for what goes on while standing.
    pub time: f32,
    /// Theirs alone: who shifts and looks when, which leg, which hand.
    pub seed: u32,
    /// An umbrella up in the right hand.
    pub umbrella: bool,
    /// Out in the rain with nothing over the head: hunched and quick.
    pub wet: bool,
    /// A bag hangs from the left hand.
    pub bag: bool,
    pub old: bool,
    /// Height of the seat for [`Doing::Bench`] and [`Doing::Levers`].
    pub seat: f32,
    /// A rider's bike against the figure (`people::bike_scale`).
    pub bike: f32,
}

impl Default for Act {
    fn default() -> Self {
        Act { doing: Doing::Up, phase: 0.0, pace: 0.0, time: 0.0, seed: 0, umbrella: false, wet: false, bag: false, old: false, seat: BENCH_SEAT, bike: 1.0 }
    }
}

/// A bone as posed: a point drawn at `x` goes to `q * x + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub q: Quat,
    pub t: Vec3,
}

impl Joint {
    pub const REST: Joint = Joint { q: Quat::IDENTITY, t: Vec3::ZERO };

    pub fn at(&self, p: Vec3) -> Vec3 {
        self.q * p + self.t
    }

    /// Where a point posed by it was drawn.
    pub fn back(&self, p: Vec3) -> Vec3 {
        self.q.inverse() * (p - self.t)
    }

    /// As a dual quaternion, the way the shader blends them.
    pub fn dual(&self) -> [[f32; 4]; 2] {
        let d = Quat::from_xyzw(self.t.x, self.t.y, self.t.z, 0.0) * self.q;
        [self.q.to_array(), [d.x * 0.5, d.y * 0.5, d.z * 0.5, d.w * 0.5]]
    }
}

pub type Bones = [Joint; SLOTS];

// ── a bike's own numbers, at the figure's scale ──────────────────────────────

/// The bottom bracket, the cranks' length, the saddle's top, the grips.
pub const BIKE_BRACKET: Vec3 = Vec3::new(0.0, 0.29, 0.0);
pub const BIKE_CRANK: f32 = 0.17;
pub const BIKE_SADDLE: Vec3 = Vec3::new(-0.17, 0.965, 0.0);
pub const BIKE_GRIP: Vec3 = Vec3::new(0.31, 1.13, 0.235);
/// Half the way between the pedals, and the wheels' axles at scale 1.
pub const BIKE_PEDAL_OUT: f32 = 0.105;
pub const BIKE_AXLE: (f32, f32) = (0.53, 0.34);

// ── small math ───────────────────────────────────────────────────────────────

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Straight lines through (x, y) points.
fn along(pts: &[(f32, f32)], x: f32) -> f32 {
    if x <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        if x <= w[1].0 {
            // Eased between points, so nothing jerks at a corner.
            return w[0].1 + (w[1].1 - w[0].1) * smooth(w[0].0, w[1].0, x);
        }
    }
    pts[pts.len() - 1].1
}

fn axes(dir: Vec3, normal: Vec3) -> Mat3 {
    let x = dir.normalize_or(Vec3::NEG_Y);
    let z = (normal - x * normal.dot(x)).normalize_or(x.any_orthonormal_vector());
    Mat3::from_cols(x, z.cross(x), z)
}

/// The turn that takes a direction and a normal to others.
fn turn(d0: Vec3, n0: Vec3, d1: Vec3, n1: Vec3) -> Quat {
    Quat::from_mat3(&(axes(d1, n1) * axes(d0, n0).transpose()))
}

/// The middle joint of a limb of bones `l1`, `l2` from `a` to `c`, bent
/// toward `pole`; and where the end gets to if `c` is out of reach.
fn two_bones(a: Vec3, c: Vec3, l1: f32, l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let d = c - a;
    let far = (l1 + l2) * 0.9995;
    let len = d.length().clamp((l1 - l2).abs() + 1e-3, far);
    let dir = d.normalize_or(Vec3::NEG_Y);
    let x = (l1 * l1 - l2 * l2 + len * len) / (2.0 * len);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    let bend = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    (a + dir * x + bend * h, a + dir * len)
}

/// 0..1 from a seed and a number, the same for ever.
fn chance(seed: u32, n: u32) -> f32 {
    (crate::hash::hash2(seed as u64, 0x706F_7365 ^ n as u64) % 10_000) as f32 / 10_000.0
}

/// A slow wander in -1..1: holds still, then moves on to another value.
fn wander(seed: u32, n: u32, time: f32, every: f32, takes: f32) -> f32 {
    let t = time / every + chance(seed, n) * 97.0;
    let k = t.floor();
    let v = |k: f32| chance(seed ^ (k as i64 as u32).wrapping_mul(0x9E37_79B9), n) * 2.0 - 1.0;
    v(k - 1.0) + (v(k) - v(k - 1.0)) * smooth(0.0, (takes / every).min(1.0), t - k)
}

// ── posing ───────────────────────────────────────────────────────────────────

/// -1 on the left (the -Z side), 1 on the right.
fn out(side: usize) -> f32 {
    side as f32 * 2.0 - 1.0
}

struct Poser<'a> {
    rig: &'a Rig,
    /// Each bone's turn, and where its joint is.
    q: [Quat; BONES],
    at: [Vec3; BONES],
}

impl<'a> Poser<'a> {
    fn new(rig: &'a Rig) -> Self {
        Poser { rig, q: [Quat::IDENTITY; BONES], at: rig.joint }
    }

    /// Where a bone's joint is, carried by its parent.
    fn hang(&self, b: usize) -> Vec3 {
        let p = PARENT[b];
        self.at[p] + self.q[p] * (self.rig.joint[b] - self.rig.joint[p])
    }

    fn set(&mut self, b: usize, q: Quat) {
        if b != bone::PELVIS {
            self.at[b] = self.hang(b);
        }
        self.q[b] = q;
    }

    /// Hips to head: the pelvis at `at`, then each one's turn.
    fn trunk(&mut self, at: Vec3, pelvis: Quat, chest: Quat, head: Quat) {
        self.at[bone::PELVIS] = at;
        self.q[bone::PELVIS] = pelvis;
        self.set(bone::SPINE, pelvis.slerp(chest, 0.5));
        self.set(bone::CHEST, chest);
        self.set(bone::NECK, chest.slerp(head, 0.45));
        self.set(bone::HEAD, head);
        for s in 0..2 {
            self.set(bone::SIDE[s] + bone::CLAVICLE, chest);
        }
    }

    /// An arm by its elbow and wrist, both already where they belong; the
    /// normal of its bend; the hand as it lies on the forearm but for `roll`
    /// about it (thumb outward) and `drop` at the wrist.
    fn arm(&mut self, s: usize, elbow: Vec3, wrist: Vec3, n1: Vec3, roll: f32, drop: f32) {
        let r = self.rig;
        let o = bone::SIDE[s];
        let (u0, f0) = (r.side(s, bone::FOREARM) - r.side(s, bone::UPPER_ARM), r.side(s, bone::HAND) - r.side(s, bone::FOREARM));
        let n0 = u0.cross(f0);
        let sh = self.hang(o + bone::UPPER_ARM);
        self.set(o + bone::UPPER_ARM, turn(u0, n0, elbow - sh, n1));
        let fore = turn(f0, n0, wrist - elbow, n1);
        self.set(o + bone::FOREARM, fore);
        let axis = (wrist - elbow).normalize_or(Vec3::NEG_Y);
        let roll = roll * out(s);
        self.set(o + bone::TWIST, Quat::from_axis_angle(axis, roll * 0.5) * fore);
        let q = Quat::from_axis_angle(axis, roll) * fore;
        // Down at the wrist: about the axis across the palm.
        let across = q * self.across(s);
        self.set(o + bone::HAND, Quat::from_axis_angle(across, drop) * q);
    }

    /// The axis a hand's fingers bend about (a positive turn closes them), as
    /// drawn: from the knuckles across to the palm's side.
    fn across(&self, s: usize) -> Vec3 {
        let r = self.rig;
        let (w, k, p) = (r.side(s, bone::HAND), r.side_point(s, point::KNUCKLE), r.side_point(s, point::PALM));
        let along = (k - w).normalize_or(Vec3::NEG_Y);
        along.cross(p - w).normalize_or(Vec3::Z)
    }

    /// Fingers closed by `f` at the knuckles and `t` further on; the thumb by
    /// `th`.
    fn fingers(&mut self, s: usize, f: f32, t: f32, th: f32) {
        let o = bone::SIDE[s];
        let q = self.q[o + bone::HAND];
        let a = self.across(s);
        let fq = q * Quat::from_axis_angle(a, f);
        self.set(o + bone::FINGERS, fq);
        self.set(o + bone::TIPS, fq * Quat::from_axis_angle(a, t));
        self.set(o + bone::THUMB, q * Quat::from_axis_angle(a, th));
    }

    /// An arm hanging from the shoulder: swung `ahead` and `away` from the
    /// body, bent by `bend`, the forearm turned `inward`, all against the
    /// chest; further away where its hand would be in the clothes.
    fn swing(&mut self, s: usize, ahead: f32, mut away: f32, bend: f32, inward: f32, roll: f32) {
        let r = self.rig;
        let o = bone::SIDE[s];
        self.set(o + bone::CLAVICLE, self.q[bone::CHEST]);
        let c = self.q[bone::CHEST];
        let (l1, l2) = (r.side(s, bone::UPPER_ARM).distance(r.side(s, bone::FOREARM)), r.side(s, bone::FOREARM).distance(r.side(s, bone::HAND)));
        let sh = self.hang(o + bone::UPPER_ARM);
        for _ in 0..3 {
            let u = Vec3::new(ahead.sin() * away.cos(), -ahead.cos() * away.cos(), away.sin() * out(s));
            // Bends forward about +Z, turned inward about the upper arm.
            let n = Quat::from_axis_angle(u, inward * out(s)) * Vec3::Z;
            let n = (n - u * n.dot(u)).normalize_or(Vec3::Z);
            let f = Quat::from_axis_angle(n, bend) * u;
            let elbow = sh + c * u * l1;
            self.arm(s, elbow, elbow + c * f * l2, c * n, roll, 0.0);
            // The knuckles, and the tips of half closed fingers.
            let (w, k) = (r.side(s, bone::HAND), r.side_point(s, point::KNUCKLE));
            let tip = k + Quat::from_axis_angle(self.across(s), 0.5) * (r.side_point(s, point::FINGERTIP) - k);
            let lacks = [k, tip].map(|p| self.lacks(s, self.at[o + bone::HAND] + self.q[o + bone::HAND] * (p - w)));
            let lacks = lacks[0].max(lacks[1]);
            if lacks < 0.002 {
                break;
            }
            away += lacks / (l1 + l2);
        }
    }

    /// How much further out a hand hanging at `p` has to be to be clear of
    /// what is worn on the hips.
    fn lacks(&self, s: usize, p: Vec3) -> f32 {
        let d = self.q[bone::PELVIS].inverse() * (p - self.at[bone::PELVIS]);
        let [ahead, behind, side] = self.rig.girth.hips;
        let e = d.x / if d.x > 0.0 { ahead } else { behind };
        // (Two thighs side by side are squarer than an ellipse.)
        side * (1.0 - e * e * e.abs()).max(0.0).cbrt() + 0.034 * self.rig.leg() / 0.85 - d.z * out(s)
    }

    /// An arm reaching for a wrist's place, the elbow toward `pole`; then the
    /// hand turned to `hand` if given (its fingers' direction and the way the
    /// palm faces).
    fn reach(&mut self, s: usize, wrist: Vec3, pole: Vec3, hand: Option<(Vec3, Vec3)>) {
        let r = self.rig;
        let o = bone::SIDE[s];
        self.set(o + bone::CLAVICLE, self.q[bone::CHEST]);
        let sh = self.hang(o + bone::UPPER_ARM);
        let (l1, l2) = (r.side(s, bone::UPPER_ARM).distance(r.side(s, bone::FOREARM)), r.side(s, bone::FOREARM).distance(r.side(s, bone::HAND)));
        let (elbow, wrist) = two_bones(sh, wrist, l1, l2, pole);
        let n = (elbow - sh).cross(wrist - elbow).normalize_or(pole.cross(wrist - sh));
        self.arm(s, elbow, wrist, n, 0.0, 0.0);
        if let Some((fingers, palm)) = hand {
            let (w, k) = (r.side(s, bone::HAND), r.side_point(s, point::KNUCKLE));
            let along0 = (k - w).normalize_or(Vec3::NEG_Y);
            let p0 = self.across(s).cross(along0);
            let q = turn(along0, p0, fingers, palm);
            // The forearm's lower half turns half as far about its length.
            let fore = self.q[o + bone::FOREARM];
            let axis = (wrist - elbow).normalize_or(Vec3::NEG_Y);
            let d = q * fore.inverse();
            let along = Vec3::new(d.x, d.y, d.z).dot(axis);
            let half = 2.0 * along.atan2(d.w);
            let half = if half > PI { half - TAU } else if half < -PI { half + TAU } else { half };
            self.set(o + bone::TWIST, Quat::from_axis_angle(axis, half * 0.5) * fore);
            self.set(o + bone::HAND, q);
        }
    }

    /// The wrist's place for a hand turned so that what it holds is at `grip`.
    fn wrist_for(&self, s: usize, grip: Vec3, fingers: Vec3, palm: Vec3) -> Vec3 {
        let r = self.rig;
        let (w, k) = (r.side(s, bone::HAND), r.side_point(s, point::KNUCKLE));
        let along0 = (k - w).normalize_or(Vec3::NEG_Y);
        let p0 = self.across(s).cross(along0);
        grip - turn(along0, p0, fingers, palm) * (r.side_point(s, point::PALM) - w)
    }

    /// A leg to its ankle, the knee toward `pole`, the foot turned to `foot`
    /// and the toes to `toes`.
    fn leg(&mut self, s: usize, ankle: Vec3, pole: Vec3, foot: Quat, toes: Quat) {
        let r = self.rig;
        let o = bone::SIDE[s];
        let (h0, k0, a0) = (r.side(s, bone::THIGH), r.side(s, bone::SHIN), r.side(s, bone::FOOT));
        let hip = self.hang(o + bone::THIGH);
        let (knee, ankle) = two_bones(hip, ankle, h0.distance(k0), k0.distance(a0), pole);
        // The knee's axis: across the way it points.
        let n0 = (a0 - h0).cross(Vec3::X);
        let n1 = (ankle - hip).normalize_or(Vec3::NEG_Y).cross(pole);
        self.set(o + bone::THIGH, turn(k0 - h0, n0, knee - hip, n1));
        self.set(o + bone::SHIN, turn(a0 - k0, n0, ankle - knee, n1));
        self.set(o + bone::FOOT, foot);
        self.set(o + bone::TOES, toes);
    }

    /// The pelvis at `at`, or as far below it as both legs need to reach their
    /// ankles.
    fn within_reach(&self, at: Vec3, pelvis: Quat, ankles: [Vec3; 2]) -> Vec3 {
        let r = self.rig;
        let long = r.leg() * 0.998;
        let over = [0, 1].map(|s| {
            let hip = at + pelvis * (r.side(s, bone::THIGH) - r.joint[bone::PELVIS]);
            let d = hip - ankles[s];
            d.y - (long * long - d.x * d.x - d.z * d.z).max(0.05).sqrt()
        });
        at - Vec3::Y * over[0].max(over[1]).max(0.0)
    }

    /// The foot's own way ahead as drawn, on the ground.
    fn foot_dir(&self, s: usize) -> Vec3 {
        ((self.rig.side_point(s, point::TOETIP) - self.rig.side_point(s, point::HEEL)) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::X)
    }

    /// A foot flat on the ground: its ankle over (`x`, `z`), its toes turned
    /// `yaw` outward, pitched by `pitch` (toes up) about its heel's edge, or
    /// (toes down) about its ball. Returns the ankle, the foot's turn and the
    /// toes'.
    fn foot(&self, s: usize, x: f32, z: f32, yaw: f32, pitch: f32, floor: f32) -> (Vec3, Quat, Quat) {
        let r = self.rig;
        let a0 = r.side(s, bone::FOOT);
        let ahead = Vec3::new(yaw.cos(), 0.0, yaw.sin() * out(s));
        let flat = turn(self.foot_dir(s), Vec3::Y, ahead, Vec3::Y);
        let across = ahead.cross(Vec3::Y);
        let q = Quat::from_axis_angle(across, pitch) * flat;
        let pivot0 = if pitch > 0.0 {
            // The shoe's back edge, a little behind the heel.
            (r.side_point(s, point::HEEL) - self.foot_dir(s) * 0.02) * Vec3::new(1.0, 0.0, 1.0)
        } else {
            r.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0)
        };
        let ankle = Vec3::new(x, floor + a0.y, z);
        let pivot = ankle + flat * (pivot0 - a0);
        (pivot + q * (a0 - pivot0), q, if pitch < 0.0 { flat } else { q })
    }

    /// How far under the hip joints someone's seat is, by their build: `k`
    /// of the leg, the trunk and the hips' width (measured on the bodies as
    /// dressed, within 2 cm).
    fn seat(&self, k: [f32; 3]) -> f32 {
        let r = self.rig;
        let hip = r.side(1, bone::THIGH);
        k[0] * r.leg() + k[1] * (r.joint[bone::NECK].y - hip.y) + k[2] * hip.z
    }

    fn done(self) -> Pose {
        Pose { at: self.at[bone::PELVIS], q: self.q }
    }
}

/// A whole pose: where the hips are and how every bone is turned. Joints
/// follow from it, so a mix of two poses never comes apart.
#[derive(Clone, Debug)]
struct Pose {
    at: Vec3,
    q: [Quat; BONES],
}

impl Pose {
    fn toward(mut self, o: &Pose, k: f32) -> Pose {
        self.at = self.at.lerp(o.at, k);
        for (a, b) in self.q.iter_mut().zip(&o.q) {
            *a = a.lerp(*b, k);
        }
        self
    }

    fn joints(&self, rig: &Rig) -> [Joint; BONES] {
        let mut at = [Vec3::ZERO; BONES];
        std::array::from_fn(|b| {
            let p = PARENT[b];
            at[b] = if b == 0 { self.at } else { at[p] + self.q[p] * (rig.joint[b] - rig.joint[p]) };
            Joint { q: self.q[b], t: at[b] - self.q[b] * rig.joint[b] }
        })
    }
}

fn yaw(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}
/// Lean ahead.
fn lean(a: f32) -> Quat {
    Quat::from_rotation_z(-a)
}
/// Lower on the right.
fn tilt(a: f32) -> Quat {
    Quat::from_rotation_x(a)
}

/// Meters a stride (two steps) covers in the figure's space at a pace.
pub fn stride(rig: &Rig, old: bool, pace: f32) -> f32 {
    rig.leg() * if old { 1.25 } else { 1.68 } * (0.5 + 0.5 * pace.clamp(0.0, 1.0))
}

/// How much of a stride each foot is on the ground.
const STANCE: f32 = 0.62;

fn walk(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let long = stride(rig, a.old, a.pace);
    let k = 0.5 + 0.5 * a.pace;
    let swingy = k * if a.old { 0.55 } else { 1.0 };
    let phi = a.phase * TAU;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let legs = rig.leg();
    // Both feet first: where they are does not depend on the body.
    let track = hips * 0.42;
    let feet: [(Vec3, Quat, Quat); 2] = [0, 1].map(|s| {
        let t = (a.phase + 0.5 * s as f32).rem_euclid(1.0);
        let toe_out = 0.10;
        let flat_x = |t: f32| long * (0.25 - t) + 0.015;
        let pitch = |t: f32| {
            let up = if a.old { 0.20 } else { 0.36 } * k;
            along(&[(0.0, up), (0.09, 0.0), (0.34, 0.0), (0.50, -0.42 * k), (STANCE, -0.86 * k), (0.70, -0.92 * k), (0.86, -0.10), (0.95, up), (1.0, up)], t)
        };
        let z = out(s) * track;
        if t < STANCE {
            // The ground carries the foot back as fast as the body moves on.
            p.foot(s, flat_x(t), z, toe_out, pitch(t), 0.0)
        } else {
            // Through the air: from where it left to where it lands, leaving
            // and arriving as fast as the ground goes by.
            let u = (t - STANCE) / (1.0 - STANCE);
            let (from, _, _) = p.foot(s, flat_x(STANCE), z, toe_out, pitch(STANCE), 0.0);
            let (to, _, _) = p.foot(s, flat_x(0.0), z, toe_out, pitch(1.0), 0.0);
            let v = -long * (1.0 - STANCE);
            let (u2, u3) = (u * u, u * u * u);
            let x = from.x * (2.0 * u3 - 3.0 * u2 + 1.0) + v * 0.9 * (u3 - 2.0 * u2 + u) + to.x * (3.0 * u2 - 2.0 * u3) + v * 0.35 * (u3 - u2);
            let (_, q, _) = p.foot(s, 0.0, z, toe_out, pitch(t), 0.0);
            // High enough that the toes clear the ground by a finger.
            let toe = q * (rig.side_point(s, point::TOETIP) - rig.side(s, bone::FOOT));
            let heel = q * (rig.side_point(s, point::HEEL) - rig.side(s, bone::FOOT));
            let line = from.y + (to.y - from.y) * smooth(0.0, 1.0, u);
            let clear = 0.022 * (u * PI).sin();
            let y = line.max(clear - toe.y.min(heel.y) + 0.004);
            (Vec3::new(x, y, z), q, q)
        }
    });
    // The hips ride over the standing leg.
    let (hi, lo) = (rig.side(0, bone::FOOT).y + legs * 0.988, rig.side(0, bone::FOOT).y + legs * (0.988 - 0.052 * k * k));
    let y = (hi + lo) * 0.5 + (hi - lo) * 0.5 * ((a.phase - 0.29) * 2.0 * TAU).cos();
    let sway = (phi - 0.9).sin() * 0.018 * k;
    // The pelvis joint over the hip joints.
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let pelvis = yaw(-0.085 * phi.cos() * k) * tilt(-0.06 * (phi - 0.7).sin() * k) * lean(0.03 + if a.old { 0.09 } else { 0.0 });
    let (hunch, bow) = if a.wet { HUNCHED } else { (0.0, 0.0) };
    let chest = yaw(0.10 * phi.cos() * swingy) * tilt(0.03 * (phi - 0.7).sin() * k) * lean(0.045 + if a.old { 0.26 } else { 0.02 * a.pace } + hunch);
    let look = wander(a.seed, 3, a.time, 5.0, 0.9) * if a.wet { 0.05 } else { 0.18 };
    let head = yaw(look) * lean(0.03 + if a.old { 0.12 } else { 0.0 } + bow);
    let at = p.within_reach(Vec3::new(0.0, y, -sway) + pelvis * up, pelvis, feet.map(|f| f.0));
    p.trunk(at, pelvis, chest, head);
    for (s, f) in feet.iter().enumerate() {
        let pole = Vec3::new(1.0, 0.12, out(s) * 0.10);
        p.leg(s, f.0, pole, f.1, f.2);
        // Each arm goes with the other side's leg.
        let w = (phi + PI * s as f32 - 0.15).cos();
        let hand = if a.bag && s == 0 { 0.3 } else { 1.0 };
        let ahead = (-0.36 * w - 0.03) * swingy * hand;
        let bend = 0.20 + (0.16 + 0.24 * (0.5 - 0.5 * (phi + PI * s as f32 - 0.55).cos())) * swingy * hand;
        // (Close to the body and bent, out of the rain.)
        let (bend, inward) = if a.wet { (bend + 1.05, 0.75) } else { (bend, 0.20) };
        if a.bag && s == 0 {
            carrying(&mut p, ahead);
            continue;
        }
        p.swing(s, ahead, 0.11, bend, inward, 0.0);
        p.fingers(s, 0.32, 0.40, 0.06);
    }
    p.done()
}

/// How much further the chest and the head lean of someone caught in the rain.
const HUNCHED: (f32, f32) = (0.12, 0.42);

/// The left arm with a bag's weight on it: straight, a little out from the
/// leg, the hand closed.
fn carrying(p: &mut Poser, ahead: f32) {
    p.swing(0, ahead, 0.17, 0.10, 0.10, 0.0);
    p.fingers(0, 1.25, 1.35, 0.55);
}

/// The way someone stands: which leg takes the weight (-1 left to 1 right).
fn weight_on(a: &Act) -> f32 {
    let w = wander(a.seed, 1, a.time, 11.0, 1.4);
    (w * 6.0).clamp(-1.0, 1.0)
}

fn stand(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let w = weight_on(a);
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let legs = rig.leg();
    let ankle = rig.side(0, bone::FOOT).y;
    let breath = (a.time * 1.5 + chance(a.seed, 7) * TAU).sin();
    // Over the leg that stands, that hip pushed out and higher.
    let list = 0.085 * w * if a.old { 0.5 } else { 1.0 };
    let turned = wander(a.seed, 2, a.time, 9.0, 1.6) * 0.12;
    let pelvis = yaw(turned * 0.4) * tilt(-list) * lean(0.02 + if a.old { 0.08 } else { 0.0 });
    let (hunch, bow) = if a.wet { HUNCHED } else { (0.0, 0.0) };
    let chest = yaw(turned) * tilt(list * 0.75) * lean(if a.old { 0.24 } else { -0.01 } + breath * 0.006 + hunch);
    let look = wander(a.seed, 4, a.time, 4.2, 0.55);
    let nod = wander(a.seed, 5, a.time, 5.3, 0.6);
    let head = yaw(turned + look * 0.75) * tilt(look * 0.06) * lean(0.04 + nod * 0.10 + if a.old { 0.08 } else { 0.0 } + bow);
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let wide = hips * (0.95 + 0.5 * chance(a.seed, 8));
    // The feet stay where they were put, one a little ahead and turned out;
    // only the hips go over to the other leg, whose knee was soft.
    let feet = [0, 1].map(|s| {
        let ahead = if (chance(a.seed, 9) < 0.5) == (s == 0) { 0.05 + 0.06 * chance(a.seed, 10) } else { 0.0 };
        p.foot(s, 0.015 + ahead, out(s) * (wide + ahead * 0.3), 0.16 + ahead * 2.2, 0.0, 0.0)
    });
    let at = p.within_reach(Vec3::new(0.0, ankle + legs * 0.992, w * hips * 0.42) + pelvis * up, pelvis, feet.map(|f| f.0));
    p.trunk(at, pelvis, chest, head);
    for (s, f) in feet.iter().enumerate() {
        let rest = (0.5 - 0.5 * w * out(s)).clamp(0.0, 1.0);
        p.leg(s, f.0, Vec3::new(1.0, 0.0, out(s) * (0.18 + 0.25 * rest)), f.1, f.2);
    }
    arms_at_ease(&mut p, a, breath);
    p.done()
}

/// What standing hands do: hang, hold each other in front, or one rests on
/// the hip.
fn arms_at_ease(p: &mut Poser, a: &Act, breath: f32) {
    let rig = p.rig;
    let how = chance(a.seed, 11);
    let (hip, chest) = (p.at[bone::PELVIS], p.q[bone::CHEST]);
    let busy = a.umbrella || a.bag;
    for s in 0..2 {
        let small = chance(a.seed, 12 + s as u32);
        if a.bag && s == 0 {
            carrying(p, 0.02);
        } else if how < 0.22 && !busy {
            // One hand in the other, low in front of the clothes.
            let grip = hip + chest * Vec3::new(rig.girth.waist[0] + 0.022 + 0.026 * s as f32, 0.035, out(s) * 0.012);
            let fingers = Vec3::new(0.04, -0.55, -out(s) * 0.9).normalize();
            let palm = Vec3::new(-1.0, 0.0, 0.0);
            let wrist = p.wrist_for(s, grip, fingers, palm);
            p.reach(s, wrist, Vec3::new(-0.35, -0.2, out(s)), Some((fingers, palm)));
            p.fingers(s, 0.10 + 0.14 * s as f32, 0.12 + 0.10 * s as f32, -0.10);
        } else if how > 0.91 && !busy && s == (how * 1000.0) as usize % 2 {
            // A hand on the hip.
            let wide = (rig.girth.waist[1] + 0.012).max(rig.girth.hips[2] + 0.004);
            let grip = hip + p.q[bone::PELVIS] * Vec3::new(0.055, 0.085, out(s) * wide);
            let fingers = Vec3::new(0.80, -0.50, out(s) * 0.04).normalize();
            let palm = Vec3::new(0.1, -0.35, -out(s)).normalize();
            let wrist = p.wrist_for(s, grip, fingers, palm);
            p.reach(s, wrist, Vec3::new(-0.45, 0.0, out(s)), Some((fingers, palm)));
            p.fingers(s, 0.08, 0.14, -0.10);
        } else {
            p.swing(s, 0.01 + 0.05 * small + breath * 0.008, 0.10 + 0.03 * small, 0.15 + 0.09 * small, 0.22, 0.0);
            p.fingers(s, 0.28 + 0.15 * small, 0.36, 0.06);
        }
    }
}

/// A phone in the left hand at the chest, the head bent to it.
fn on_the_phone(p: &mut Poser, a: &Act, both: bool) {
    let c = p.at[bone::CHEST];
    let q = p.q[bone::PELVIS].slerp(p.q[bone::CHEST], 0.5);
    let sway = (a.time * 0.7 + chance(a.seed, 21) * TAU).sin() * 0.006;
    let grip = c + q * (Vec3::new(0.305, 0.105 + sway, -0.035) * (p.rig.leg() / 0.85));
    let head = p.q[bone::HEAD];
    let down = yaw(-0.10) * lean(0.46 + 0.03 * wander(a.seed, 22, a.time, 6.0, 0.5));
    p.set(bone::NECK, p.q[bone::CHEST].slerp(down, 0.5));
    p.set(bone::HEAD, head.slerp(down, 0.9));
    // (It lies aslant in the palm, the fingers around its far edge.)
    let fingers = q * Vec3::new(0.50, 0.44, 0.74).normalize();
    let palm = q * Vec3::new(-0.65, 0.76, 0.0).normalize();
    let wrist = p.wrist_for(0, grip, fingers, palm);
    p.reach(0, wrist, Vec3::new(-0.30, -1.0, -0.35), Some((fingers, palm)));
    p.fingers(0, 0.26, 0.95, 0.18);
    if both {
        // The other hand's thumb types.
        let tap = (a.time * 7.0).sin().max(0.0) * smooth(0.0, 0.3, (a.time * 0.23 + chance(a.seed, 23)).fract() - 0.45) * 0.012;
        let grip = grip + q * Vec3::new(0.0, -0.010 - tap, 0.055);
        let fingers = q * Vec3::new(0.62, 0.55, -0.60).normalize();
        let wrist = p.wrist_for(1, grip, fingers, palm);
        p.reach(1, wrist, Vec3::new(-0.30, -1.0, 0.35), Some((fingers, palm)));
        p.fingers(1, 0.70, 0.75, 0.25);
    }
}

/// Telling something: one hand or both drawing it in the air, the head going
/// along.
fn telling(p: &mut Poser, a: &Act) {
    let size = p.rig.leg() / 0.85;
    let c = p.at[bone::CHEST];
    let q = p.q[bone::CHEST];
    let t = a.time * (1.7 + 0.5 * chance(a.seed, 31));
    // Speaks for a while, then listens, hands down.
    let speaks = smooth(-0.15, 0.25, wander(a.seed, 32, a.time, 6.5, 1.0));
    let both = chance(a.seed, 33) < 0.45;
    let nod = 0.05 * (t * 1.3).sin() * speaks;
    p.set(bone::HEAD, p.q[bone::CHEST].slerp(p.q[bone::HEAD], 0.3) * lean(0.03 + nod));
    for s in 0..2 {
        if speaks < 0.01 || (s == 0 && !both) || (s == 1 && a.umbrella) || (s == 0 && a.bag) {
            continue;
        }
        let o = bone::SIDE[s];
        let rest: [Quat; 8] = std::array::from_fn(|i| p.q[o + i]);
        let f = t + s as f32 * 0.7;
        let at = Vec3::new(0.27 + 0.05 * (f * 0.9).sin(), -0.03 + 0.06 * (f * 1.6).sin(), out(s) * (0.15 + 0.045 * (f * 1.1).cos())) * size;
        let fingers = q * Vec3::new(0.85, 0.35 + 0.15 * (f * 1.6).sin(), -out(s) * 0.45).normalize();
        let palm = q * Vec3::new(-0.25, 0.55 + 0.35 * (f * 0.8).sin(), -out(s) * 0.75).normalize();
        p.reach(s, c + q * at, Vec3::new(-0.35, -0.9, out(s) * 0.45), Some((fingers, palm)));
        p.fingers(s, 0.22, 0.30, 0.0);
        for (i, r) in rest.iter().enumerate() {
            let b = o + i;
            let q = r.slerp(p.q[b], speaks);
            p.set(b, q);
        }
    }
}

/// The right hand holds an umbrella upright before the shoulder.
fn holding_up(p: &mut Poser) {
    let (grip, fingers, palm) = umbrella_grip(p.rig, p.at[bone::CHEST], p.at[bone::HEAD]);
    let wrist = p.wrist_for(1, grip, fingers, palm);
    p.reach(1, wrist, Vec3::new(-0.30, -1.0, 0.25), Some((fingers, palm)));
    p.fingers(1, 1.25, 1.35, 0.55);
}

/// Where an umbrella's grip is, the fingers around it and the palm's way: at
/// the shoulder's height, its shaft ([`umbrella_turn`]) going up past the
/// right eye, a hand's breadth before it and beside it. [r45-polish] Measured
/// from the head: a child's is nearly as big as a grown-up's, and by the
/// length of its legs the shaft went in at the chin and out at the forehead.
fn umbrella_grip(rig: &Rig, chest: Vec3, head: Vec3) -> (Vec3, Vec3, Vec3) {
    let size = rig.leg() / 0.85;
    let by = head + rig.point[point::EYE[1]] - rig.joint[bone::HEAD] + Vec3::new(0.13, 0.0, 0.09);
    let up = umbrella_turn(0.0) * Vec3::Y;
    let y = chest.y + 0.055 * size;
    (by + up * ((y - by.y) / up.y), Vec3::new(0.80, 0.10, -0.59).normalize(), Vec3::new(-0.59, 0.0, -0.80).normalize())
}

/// How an umbrella leans: back over the head and in over the other shoulder.
fn umbrella_turn(sway: f32) -> Quat {
    lean(-0.10 + 0.02 * sway) * tilt(-0.10)
}

/// On a bench, the hands on the thighs; or in a machine's seat, upright, the
/// hands on its `levers`.
fn on_a_seat(rig: &Rig, a: &Act, levers: bool) -> Pose {
    let mut p = Poser::new(rig);
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let back = if levers { -0.06 } else { -0.10 - 0.12 * chance(a.seed, 41) + if a.old { 0.16 } else { 0.0 } };
    let breath = (a.time * 1.4 + chance(a.seed, 7) * TAU).sin() * 0.006;
    let look = wander(a.seed, 4, a.time, 4.6, 0.6);
    let pelvis = lean(back - 0.08);
    let chest = lean(back + 0.10 + breath) * yaw(look * 0.10);
    let head = yaw(look * 0.7) * lean(0.05 + 0.08 * wander(a.seed, 5, a.time, 5.0, 0.6));
    p.trunk(Vec3::new(0.0, a.seat + p.seat(ON_A_BENCH), 0.0) + pelvis * up, pelvis, chest, head);
    let thigh = rig.side(0, bone::THIGH).distance(rig.side(0, bone::SHIN));
    // (In a skirt with the knees together.)
    let (apart, toed, aside) = if rig.skirt { (0.42 + 0.12 * chance(a.seed, 42), 0.04, -0.08) } else { (1.05 + 0.9 * chance(a.seed, 42), 0.16, 0.10) };
    for s in 0..2 {
        let far = thigh * 0.98 + 0.05 * (chance(a.seed, 43 + s as u32) - 0.35);
        let f = p.foot(s, far, out(s) * hips * apart, toed, 0.0, 0.0);
        p.leg(s, f.0, Vec3::new(0.55, 1.0, out(s) * aside), f.1, f.2);
    }
    for s in 0..2 {
        if levers {
            // To and fro a little: something moves at the end of the boom.
            let push = wander(a.seed, 46 + s as u32, a.time, 2.1, 1.0) * 0.045;
            let grip = Vec3::new(0.31 + push, a.seat + 0.27, out(s) * 0.27);
            let (fingers, palm) = (Vec3::new(0.70, -0.62, -out(s) * 0.35).normalize(), Vec3::new(0.25, -0.40, -out(s) * 0.88).normalize());
            let wrist = p.wrist_for(s, grip, fingers, palm);
            p.reach(s, wrist, Vec3::new(-0.6, -0.8, out(s) * 0.35), Some((fingers, palm)));
            p.fingers(s, 1.05, 1.10, 0.45);
            continue;
        }
        lap(&mut p, rig, a, s, 0.75);
    }
    p.done()
}

/// A hand on the thigh of someone who sits, or on the cloth that spans both.
/// (Once the legs are where they belong.)
/// `elbow`: how far out it goes (in a vehicle someone may sit right beside).
fn lap(p: &mut Poser, rig: &Rig, a: &Act, s: usize, elbow: f32) {
    let (hip, knee) = (p.at[bone::SIDE[s] + bone::THIGH], p.at[bone::SIDE[s] + bone::SHIN]);
    let on = hip.lerp(knee, 0.56 + 0.12 * chance(a.seed, 45 + s as u32)) + Vec3::new(0.0, rig.girth.thigh, 0.0) - Vec3::new(0.0, 0.017, out(s) * 0.02) * (rig.leg() / 0.85);
    let fingers = Vec3::new(0.86, -0.12, -out(s) * 0.42).normalize();
    let palm = Vec3::new(-0.12, -1.0, 0.0).normalize();
    let wrist = p.wrist_for(s, on, fingers, palm);
    p.reach(s, wrist, Vec3::new(-0.7, -0.25, out(s) * elbow), Some((fingers, palm)));
    p.fingers(s, 0.25, 0.35, 0.0);
}

fn on_the_ground(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let look = wander(a.seed, 4, a.time, 5.0, 0.6);
    let pelvis = lean(-0.20);
    let chest = lean(0.20) * yaw(look * 0.08);
    let head = yaw(look * 0.6) * lean(0.10 + 0.10 * wander(a.seed, 5, a.time, 5.0, 0.6));
    p.trunk(Vec3::new(-0.05, p.seat([0.047, 0.435, -1.857]), 0.0) + pelvis * up, pelvis, chest, head);
    let (apart, toed, aside) = if rig.skirt { (0.46, 0.04, -0.06) } else { (1.25, 0.18, 0.16) };
    let mut knees = [Vec3::ZERO; 2];
    for s in 0..2 {
        let f = p.foot(s, (0.42 + 0.10 * chance(a.seed, 51 + s as u32)) * size, out(s) * hips * apart, toed, 0.0, 0.0);
        p.leg(s, f.0, Vec3::new(0.25, 1.0, out(s) * aside), f.1, f.2);
        knees[s] = p.at[bone::SIDE[s] + bone::SHIN];
    }
    for (s, knee) in knees.iter().enumerate() {
        // Forearms over the knees, hands hanging in front, one over the
        // other where the knees are together.
        let hangs = if rig.skirt { Vec3::new(0.060, 0.056 - 0.040 * s as f32, out(s) * 0.012) } else { Vec3::new(0.055, 0.052, -out(s) * 0.055) };
        let wrist = *knee + hangs * size;
        let fingers = Vec3::new(0.62, -0.62, -out(s) * 0.45).normalize();
        let palm = Vec3::new(-0.60, -0.75, 0.0).normalize();
        p.reach(s, wrist, Vec3::new(-0.35, -0.45, out(s) * 0.85), Some((fingers, palm)));
        p.fingers(s, 0.35, 0.45, 0.05);
    }
    p.done()
}

/// On the back on a towel or a blanket: one knee up or neither, an arm under
/// the head or on the belly.
fn on_the_back(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let breath = (a.time * 1.2 + chance(a.seed, 7) * TAU).sin() * 0.008;
    let look = wander(a.seed, 4, a.time, 9.0, 1.2);
    // The trunk back until it is level; what lies under the head lifts it.
    let (pelvis, chest) = (lean(-1.53), lean(-1.50 + breath));
    let head = yaw(look * 0.35) * lean(-1.28);
    let [ahead, behind, _] = rig.girth.hips;
    p.trunk(Vec3::new(0.0, behind * 0.86, 0.0) + pelvis * up, pelvis, chest, head);
    let bent = chance(a.seed, 91);
    for s in 0..2 {
        let long = rig.leg();
        // (The foot stands on its heel, the toes up and out; or flat, the
        // knee over it.)
        let f = if bent < 0.55 && s == (bent * 100.0) as usize % 2 { p.foot(s, long * 0.60, out(s) * hips * 1.2, 0.10, 0.0, 0.0) } else { p.foot(s, long * 0.985, out(s) * hips * 1.5, 0.22, 1.28, 0.0) };
        p.leg(s, f.0, Vec3::new(0.25, 1.0, out(s) * 0.22), f.1, f.1);
        let arm = chance(a.seed, 93 + s as u32);
        let (grip, fingers, palm, pole) = if arm < 0.34 {
            // Under the head.
            (p.at[bone::HEAD] + Vec3::new(-0.09, -0.035, out(s) * 0.055) * size, Vec3::new(-0.35, 0.0, -out(s) * 0.93), Vec3::Y, Vec3::new(-0.35, 0.05, out(s)))
        } else if arm < 0.62 {
            // On the belly.
            (p.at[bone::SPINE] + Vec3::new(0.02, 0.0, out(s) * 0.055) * size + Vec3::Y * (ahead + 0.012), Vec3::new(0.25, -0.05, -out(s) * 0.96), Vec3::NEG_Y, Vec3::new(0.0, 0.15, out(s)))
        } else {
            // Beside them.
            (Vec3::new(0.02 * size, 0.018, out(s) * (hips * 2.0 + 0.20 * size)), Vec3::new(0.97, 0.0, out(s) * 0.22), Vec3::NEG_Y, Vec3::new(-0.2, 0.25, out(s)))
        };
        let fingers = fingers.normalize();
        let wrist = p.wrist_for(s, grip, fingers, palm);
        p.reach(s, wrist, pole, Some((fingers, palm)));
        p.fingers(s, 0.22, 0.30, 0.0);
    }
    p.done()
}

/// Where the branch pipe of someone behind a hose is: from the hose's
/// coupling at their side to its tip, which the water leaves. [r45-crew] The
/// steeper it points up, the lower its foot is held and the further ahead.
pub fn hose(rig: &Rig, tilt: Tilt) -> (Vec3, Vec3) {
    let (size, up) = (rig.leg() / 0.85, tilt.angle());
    // (Pointed down it is held higher and closer: the left arm does not reach
    // it else.)
    let down = up.min(0.0);
    let from = Vec3::new(0.05 + 0.09 * up.max(0.0) + 0.05 * down, 0.99 - 0.07 * up - 0.09 * down, 0.165 + 0.06 * down);
    (from * size, (from + Vec3::new(0.728 * up.cos(), 0.728 * up.sin(), -0.08)) * size)
}

/// Where the hose behind that pipe is down on the ground: the line it is the
/// end of comes from there.
pub fn hose_end(rig: &Rig, tilt: Tilt) -> Vec3 {
    hose(rig, tilt).0 * Vec3::new(1.0, 0.0, 1.0) + Vec3::new(-0.95, 0.035, 0.014)
}

/// Behind a hose that pushes back: one foot ahead, leaning into it, the eyes
/// on where its water goes.
fn braced(rig: &Rig, a: &Act, tilt: Tilt) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let sway = wander(a.seed, 71, a.time, 1.7, 1.4) * 0.012;
    let feet = [p.foot(0, 0.27 * size, -hips * 1.15, 0.12, 0.0, 0.0), p.foot(1, -0.25 * size, hips * 1.30, 0.55, 0.0, 0.0)];
    let pelvis = yaw(-0.30) * lean(0.10);
    let steep = tilt.angle();
    // (Bent over it where the water goes down.)
    let chest = yaw(-0.20) * lean(0.21 - 0.12 * steep.max(0.0) - 0.28 * steep.min(0.0) + sway);
    let head = yaw(wander(a.seed, 4, a.time, 4.0, 0.6) * 0.15) * lean(0.12 - 0.45 * steep);
    let at = Vec3::new(0.02 * size, rig.side(0, bone::FOOT).y + rig.leg() * 0.95, 0.0) + pelvis * up;
    let at = p.within_reach(at, pelvis, feet.map(|f| f.0));
    p.trunk(at, pelvis, chest, head);
    for (s, f) in feet.iter().enumerate() {
        p.leg(s, f.0, Vec3::new(1.0, 0.0, out(s) * 0.32), f.1, f.2);
    }
    let (from, to) = hose(rig, tilt);
    // The right hand over it by the valve, the left one under it further on:
    // as on a pipe that is nearly level, turned with it.
    let with = Quat::from_rotation_z(steep - 0.22);
    for (s, k, fingers, palm) in [(1, 0.16, Vec3::new(0.38, -0.30, -0.87), Vec3::new(-0.05, -0.93, 0.36)), (0, 0.55 + 0.09 * steep.min(0.0), Vec3::new(0.40, 0.18, 0.90), Vec3::new(-0.15, 0.96, 0.20))] {
        let (fingers, palm) = (with * fingers.normalize(), with * palm.normalize());
        let wrist = p.wrist_for(s, from.lerp(to, k) - palm * 0.030, fingers, palm);
        p.reach(s, wrist, Vec3::new(-0.45, -0.75, out(s) * 0.65), Some((fingers, palm)));
        p.fingers(s, 1.15, 1.25, 0.50);
    }
    p.done()
}

/// [r46-boats] Hauling a net in over a rail before them, hand over hand: one
/// hand pulls to the belt while the other goes out for the next hold, and the
/// back goes with them.
fn hauling(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let t = a.time * (1.9 + 0.6 * chance(a.seed, 75)) + chance(a.seed, 76) * TAU;
    let back = 0.5 + 0.5 * (2.0 * t).cos();
    let feet = [p.foot(0, 0.21 * size, -hips * 1.30, 0.16, 0.0, 0.0), p.foot(1, -0.19 * size, hips * 1.30, 0.42, 0.0, 0.0)];
    let pelvis = yaw(-0.08) * lean(0.12 - 0.06 * back);
    let chest = yaw(-0.06 + 0.13 * t.sin()) * lean(0.40 - 0.16 * back);
    let head = yaw(wander(a.seed, 4, a.time, 4.0, 0.6) * 0.20) * lean(0.32);
    let at = Vec3::new((0.03 - 0.05 * back) * size, rig.side(0, bone::FOOT).y + rig.leg() * 0.955, 0.0) + pelvis * up;
    let at = p.within_reach(at, pelvis, feet.map(|f| f.0));
    p.trunk(at, pelvis, chest, head);
    for (s, f) in feet.iter().enumerate() {
        p.leg(s, f.0, Vec3::new(1.0, 0.0, out(s) * 0.30), f.1, f.2);
    }
    for s in 0..2 {
        // Out over the net as it goes, along it as it comes.
        let (sin, cos) = (t + s as f32 * PI).sin_cos();
        let grip = Vec3::new(0.43 + 0.13 * sin, 0.90 - 0.07 * sin + 0.055 * cos.max(0.0), out(s) * 0.10) * size;
        let (fingers, palm) = (Vec3::new(0.45, -0.20, -out(s) * 0.86).normalize(), Vec3::new(-0.10, -0.95, out(s) * 0.18).normalize());
        let wrist = p.wrist_for(s, grip, fingers, palm);
        p.reach(s, wrist, Vec3::new(-0.50, -0.70, out(s) * 0.55), Some((fingers, palm)));
        let shut = if cos > 0.0 { 0.55 } else { 1.0 };
        p.fingers(s, 1.10 * shut, 1.25 * shut, 0.50);
    }
    p.done()
}

/// The right hand on a lever of the panel before them, the eyes on its
/// gauges; now and then it goes to the next one.
fn at_the_panel(p: &mut Poser, a: &Act) {
    let size = p.rig.leg() / 0.85;
    let q = p.q[bone::CHEST];
    let to = wander(a.seed, 72, a.time, 5.0, 0.8);
    let grip = p.at[bone::CHEST] + q * (Vec3::new(0.41, 0.045 + 0.05 * wander(a.seed, 73, a.time, 5.0, 0.8), 0.10 + 0.09 * to) * size);
    let down = yaw(-0.10 * to) * lean(0.30);
    p.set(bone::NECK, q.slerp(down, 0.5));
    p.set(bone::HEAD, down);
    let (fingers, palm) = (q * Vec3::new(0.86, 0.10, -0.32).normalize(), q * Vec3::new(0.10, -0.97, -0.10).normalize());
    let wrist = p.wrist_for(1, grip, fingers, palm);
    p.reach(1, wrist, Vec3::new(-0.35, -0.85, 0.45), Some((fingers, palm)));
    p.fingers(1, 0.95, 1.05, 0.40);
}

/// Arms up at a game: both and open, or one with a fist, waving in time.
fn cheering(p: &mut Poser, a: &Act) {
    let size = p.rig.leg() / 0.85;
    let (c, q) = (p.at[bone::CHEST], p.q[bone::CHEST]);
    let t = a.time * (4.6 + 1.8 * chance(a.seed, 81)) + chance(a.seed, 82) * TAU;
    let fist = chance(a.seed, 83);
    for s in 0..2 {
        if fist < 0.34 && s == (fist * 1000.0) as usize % 2 {
            continue;
        }
        let f = (t + 0.5 * s as f32).sin();
        let at = Vec3::new(0.10 + 0.05 * f, 0.58 + 0.06 * chance(a.seed, 84 + s as u32) + 0.035 * f, out(s) * (0.25 + 0.08 * chance(a.seed, 86 + s as u32))) * size;
        let fingers = q * Vec3::new(0.12 + 0.10 * f, 0.98, out(s) * 0.15).normalize();
        let palm = q * Vec3::new(0.95, -0.12, -out(s) * 0.30).normalize();
        p.reach(s, c + q * at, Vec3::new(-0.10, -0.35, out(s)), Some((fingers, palm)));
        let shut = if fist < 0.34 { 1.35 } else { 0.10 };
        p.fingers(s, shut, shut, shut * 0.4);
    }
}

/// Treading water: upright, a little ahead, the arms sculling just under
/// the surface.
fn swimming(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let t = a.time * 2.2 + chance(a.seed, 95) * TAU;
    let (pelvis, chest) = (lean(0.42), lean(0.34));
    let head = yaw(wander(a.seed, 4, a.time, 4.5, 0.7) * 0.6) * lean(0.02);
    // The shoulders a hand's width under the surface.
    let high = (rig.side(0, bone::UPPER_ARM).y - rig.joint[bone::PELVIS].y) * 0.93;
    let at = Vec3::new(-0.12 * size, -high - 0.075 * size + 0.022 * t.sin(), 0.0);
    p.trunk(at + pelvis * up, pelvis, chest, head);
    for s in 0..2 {
        // Legs kick by turns, feet pointed.
        let k = (t + PI * s as f32).sin();
        let hip = p.at[bone::PELVIS] + pelvis * (rig.side(s, bone::THIGH) - rig.joint[bone::PELVIS]);
        let ankle = hip + Vec3::new(-0.16 - 0.16 * k, -0.90 + 0.05 * k, out(s) * hips * 0.4) * rig.leg();
        let foot = lean(0.75);
        p.leg(s, ankle, Vec3::new(1.0, 0.1, out(s) * 0.25), foot, foot);
        let w = (t * 0.8).sin();
        let wrist = p.at[bone::CHEST] + Vec3::new(0.24 + 0.09 * w, 0.115 - 0.02 * w, out(s) * (0.40 + 0.12 * w)) * size;
        let fingers = Vec3::new(0.62, 0.05, out(s) * 0.78).normalize();
        // (The elbows out to the sides: over a float ring, if one holds them.)
        p.reach(s, wrist, Vec3::new(-0.35, -0.2, out(s) * 0.9), Some((fingers, Vec3::new(0.0, -0.96, -out(s) * 0.25 * w).normalize())));
        p.fingers(s, 0.12, 0.18, 0.0);
    }
    p.done()
}

/// One knee and that foot's toes on the ground, the other foot flat ahead with
/// a forearm across its knee; the free hand sees to someone on the ground.
fn kneeling(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let (thigh, shin) = (rig.side(1, bone::THIGH).distance(rig.side(1, bone::SHIN)), rig.side(1, bone::SHIN).distance(rig.side(1, bone::FOOT)));
    let busy = wander(a.seed, 75, a.time, 2.4, 0.9);
    let (pelvis, chest) = (lean(0.14), yaw(-0.16) * lean(0.46 + 0.03 * busy));
    let head = yaw(-0.10 + 0.10 * busy) * lean(0.74);
    let knee = 0.062 * size;
    p.trunk(Vec3::new(0.0, knee + thigh * 0.985, 0.0) + pelvis * up, pelvis, chest, head);
    let ahead = p.foot(0, thigh * 0.94, -hips * 1.45, 0.16, 0.0, 0.0);
    p.leg(0, ahead.0, Vec3::new(0.6, 1.0, -0.20), ahead.1, ahead.2);
    // (On its toes: the ball of the foot comes up as much as they are thick.)
    let steep = 1.20f32;
    let behind = p.foot(1, -shin * 0.94 - 0.09 * size, hips * 1.15, 0.05, -steep, rig.side(1, bone::TOES).y * (1.0 - steep.cos()));
    p.leg(1, behind.0, Vec3::new(1.0, -0.55, 0.05), behind.1, behind.2);
    let over = p.at[bone::SIDE[0] + bone::SHIN] + Vec3::new(0.050, 0.060, 0.035) * size;
    let fingers = Vec3::new(0.62, -0.62, 0.45).normalize();
    p.reach(0, over, Vec3::new(-0.35, -0.45, -0.85), Some((fingers, Vec3::new(-0.60, -0.75, 0.0).normalize())));
    p.fingers(0, 0.35, 0.45, 0.05);
    let at = Vec3::new(0.52 + 0.04 * busy, 0.25 + 0.025 * wander(a.seed, 76, a.time, 1.7, 0.6), 0.10) * size;
    let (fingers, palm) = (Vec3::new(0.72, -0.62, -0.30).normalize(), Vec3::new(-0.52, -0.80, -0.20).normalize());
    let wrist = p.wrist_for(1, at, fingers, palm);
    p.reach(1, wrist, Vec3::new(-0.45, -0.35, 0.85), Some((fingers, palm)));
    p.fingers(1, 0.40, 0.50, 0.15);
    p.done()
}

/// How far someone with the hips at `hip` bends ahead, `least` at the least,
/// for their arms to reach grips at `grip` (z: how far out) easily.
fn bend_to_reach(rig: &Rig, hip: Vec3, grip: Vec3, least: f32) -> f32 {
    let arm = rig.side(0, bone::UPPER_ARM).distance(rig.side(0, bone::FOREARM)) + rig.side(0, bone::FOREARM).distance(rig.side(0, bone::HAND));
    let (reach, grip) = ((arm + 0.06 * rig.leg() / 0.85) * 0.93, grip * Vec3::new(1.0, 1.0, -1.0));
    let mut bent = least;
    for _ in 0..12 {
        let shoulder = hip + lean(bent) * (rig.side(0, bone::UPPER_ARM) - rig.side(0, bone::THIGH));
        if shoulder.distance(grip) < reach {
            break;
        }
        bent += 0.07;
    }
    bent
}

/// [`Poser::seat`]'s measures of someone on a seat.
const ON_A_BENCH: [f32; 3] = [0.047, 0.335, -1.174];

fn astride(rig: &Rig, a: &Act, on: &Saddle) -> Pose {
    let mut p = Poser::new(rig);
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let look = wander(a.seed, 4, a.time, 4.0, 0.5);
    let bent = bend_to_reach(rig, Vec3::ZERO, on.grip, on.lean);
    let pelvis = lean(on.lean * 0.5 - 0.06);
    p.trunk(pelvis * up, pelvis, lean(bent), yaw(look * 0.35) * lean(0.03 + bent * 0.10));
    for s in 0..2 {
        let side = Vec3::new(1.0, 1.0, out(s));
        let peg = on.peg * side;
        // The ball of the foot on it, the heel a little lower; the further
        // ahead it is, the more the toes point up.
        let ahead = if on.board { 0.0 } else { 0.10 + 0.6 * peg.x.atan2(-peg.y).clamp(-0.2, 1.4) };
        let f = p.foot(s, 0.0, 0.0, 0.10, ahead, 0.0);
        let ball = f.0 + f.1 * (rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0) - rig.side(s, bone::FOOT));
        p.leg(s, f.0 + peg - ball, Vec3::new(0.8, 0.8, out(s) * 0.55), f.1, f.1);
        let fingers = Vec3::new(0.93, -0.30, -out(s) * 0.14).normalize();
        let palm = Vec3::new(-0.30, -0.93, 0.0).normalize();
        let wrist = p.wrist_for(s, on.grip * side, fingers, palm);
        p.reach(s, wrist, Vec3::new(-0.35, -0.7, out(s) * 0.75), Some((fingers, palm)));
        p.fingers(s, 1.20, 1.25, 0.60);
    }
    p.done()
}

fn on_a_bike(rig: &Rig, a: &Act) -> Pose {
    let mut p = Poser::new(rig);
    let size = rig.leg() / 0.85;
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let pelvis = lean(0.22);
    let hip = BIKE_SADDLE + Vec3::new(0.03, 0.055 * size, 0.0);
    let bent = bend_to_reach(rig, hip, BIKE_GRIP, 0.10);
    let look = wander(a.seed, 4, a.time, 4.0, 0.5);
    let chest = lean(bent + 0.04);
    let head = yaw(look * 0.35) * lean(0.04 + bent * 0.12);
    p.trunk(hip + pelvis * up, pelvis, chest, head);
    for s in 0..2 {
        // Pedaling forward: top, front, bottom.
        let c = -(a.phase + 0.5 * s as f32) * TAU;
        let pedal = BIKE_BRACKET + Vec3::new(c.cos() * BIKE_CRANK, c.sin() * BIKE_CRANK, out(s) * BIKE_PEDAL_OUT);
        // The ball of the foot on the pedal, the heel a little up at the back.
        let pitch = -0.16 - 0.22 * (c + 2.4).cos().max(0.0);
        let (a0, b0) = (rig.side(s, bone::FOOT), rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0));
        let ahead = Vec3::new(1.0, 0.0, out(s) * 0.05).normalize();
        let flat = turn(p.foot_dir(s), Vec3::Y, ahead, Vec3::Y);
        let q = Quat::from_axis_angle(ahead.cross(Vec3::Y), pitch) * flat;
        let ankle = pedal + Vec3::new(0.0, 0.012, 0.0) + q * (a0 - b0);
        p.leg(s, ankle, Vec3::new(1.0, 0.35, out(s) * 0.10), q, q);
        let grip = Vec3::new(BIKE_GRIP.x, BIKE_GRIP.y, out(s) * BIKE_GRIP.z);
        let fingers = Vec3::new(0.93, -0.28, -out(s) * 0.12).normalize();
        let palm = Vec3::new(-0.28, -0.93, 0.0).normalize();
        let wrist = p.wrist_for(s, grip, fingers, palm);
        p.reach(s, wrist, Vec3::new(-0.35, -0.8, out(s) * 0.55), Some((fingers, palm)));
        p.fingers(s, 1.20, 1.25, 0.60);
    }
    p.done()
}

/// In a vehicle's seat, at its wheel or only riding along.
fn aboard(rig: &Rig, a: &Act, seat: &CarSeat, wheel: Option<&Wheel>) -> Pose {
    let mut p = Poser::new(rig);
    let up = rig.joint[bone::PELVIS] - (rig.side(0, bone::THIGH) + rig.side(1, bone::THIGH)) * 0.5;
    let hips = (rig.side(1, bone::THIGH).z - rig.side(0, bone::THIGH).z) * 0.5;
    let look = wander(a.seed, 4, a.time, 4.0, 0.5);
    let pelvis = lean(-0.02 - seat.recline);
    let chest = lean(0.10 - seat.recline);
    let head = match wheel {
        Some(w) => yaw(look * 0.35 + w.turn * 0.12) * lean(0.02),
        None => yaw(look * 0.8) * lean(0.04),
    };
    p.trunk(pelvis * up, pelvis, chest, head);
    for s in 0..2 {
        // Heels on the floor, the right foot on the pedal.
        let pitch = if wheel.is_none() { 0.22 } else if s == 1 { 0.62 } else { 0.50 };
        let (a0, h0) = (rig.side(s, bone::FOOT), rig.side_point(s, point::HEEL));
        let ahead = Vec3::new(1.0, 0.0, out(s) * 0.12).normalize();
        let q = Quat::from_axis_angle(ahead.cross(Vec3::Y), pitch) * turn(p.foot_dir(s), Vec3::Y, ahead, Vec3::Y);
        let heel = Vec3::new(seat.feet.0, seat.feet.1, out(s) * hips * 0.95);
        p.leg(s, heel + q * (a0 - h0), Vec3::new(0.35, 1.0, out(s) * 0.16), q, q);
        let Some(w) = wheel else {
            lap(&mut p, rig, a, s, 0.10);
            continue;
        };
        let t = w.grip(s);
        let grip = w.rim(t);
        // Around the rim: the fingers ahead over it, the palm in to it.
        let rim = (w.rim(t + 0.05) - w.rim(t - 0.05)).normalize_or(Vec3::Y) * out(s);
        let face = Quat::from_rotation_z(-w.tilt) * Vec3::X;
        let palm = (w.center - grip).normalize_or(Vec3::NEG_Y);
        let fingers = (face * 0.80 + rim * 0.60).normalize();
        let wrist = p.wrist_for(s, grip, fingers, palm);
        p.reach(s, wrist, Vec3::new(-0.35, -0.9, out(s) * 0.55), Some((fingers, palm)));
        p.fingers(s, 1.15, 1.20, 0.55);
    }
    p.done()
}

/// Every bone of someone doing something.
pub fn bones(rig: &Rig, a: &Act) -> Bones {
    finish(rig, a, pose(rig, a))
}

/// The body as drawn but for the arms, which hang: how what lies on the
/// clothes is put on.
pub fn upright(rig: &Rig) -> Bones {
    let mut p = Poser::new(rig);
    for s in 0..2 {
        p.swing(s, 0.0, 0.10, 0.18, 0.20, 0.0);
        p.fingers(s, 0.4, 0.5, 0.1);
    }
    finish(rig, &Act::default(), p.done())
}

/// On the way from one thing to another, `k` of it (0 to 1).
pub fn between(rig: &Rig, from: &Act, to: &Act, k: f32) -> Bones {
    finish(rig, to, pose(rig, from).toward(&pose(rig, to), smooth(0.0, 1.0, k)))
}

fn pose(rig: &Rig, a: &Act) -> Pose {
    match a.doing {
        Doing::Bench | Doing::Levers => on_a_seat(rig, a, a.doing == Doing::Levers),
        Doing::Ground => on_the_ground(rig, a),
        Doing::Lie => on_the_back(rig, a),
        Doing::Ride => on_a_bike(rig, a),
        Doing::Drive(w) => aboard(rig, a, &w.seat, Some(&w)),
        Doing::RideAlong(seat) => aboard(rig, a, &seat, None),
        Doing::Hose(tilt) => braced(rig, a, tilt),
        Doing::Swim => swimming(rig, a),
        Doing::Kneel => kneeling(rig, a),
        Doing::Astride(on) => astride(rig, a, &on),
        Doing::Haul => hauling(rig, a),
        Doing::Up | Doing::Phone | Doing::Talk | Doing::Panel | Doing::Cheer => {
            let going = smooth(0.0, 0.22, a.pace);
            let legs = if going >= 1.0 {
                walk(rig, a)
            } else {
                let s = stand(rig, a);
                if going > 0.0 { s.toward(&walk(rig, a), going) } else { s }
            };
            // The hands' own business, over whatever the legs do.
            let mut p = Poser::new(rig);
            p.at[bone::PELVIS] = legs.at;
            p.q = legs.q;
            for b in 1..BONES {
                p.at[b] = p.hang(b);
            }
            match a.doing {
                Doing::Phone => on_the_phone(&mut p, a, !a.umbrella && a.pace < 0.2 && chance(a.seed, 24) < 0.6),
                Doing::Talk => telling(&mut p, a),
                Doing::Panel => at_the_panel(&mut p, a),
                Doing::Cheer => cheering(&mut p, a),
                _ => {}
            }
            if a.umbrella {
                holding_up(&mut p);
            }
            p.done()
        }
    }
}

/// A pose's joints, and what moves with them: a bike's wheels and cranks, or
/// what hangs from the hands.
fn finish(rig: &Rig, a: &Act, pose: Pose) -> Bones {
    let mut out = [Joint::REST; SLOTS];
    out[..BONES].copy_from_slice(&pose.joints(rig));
    around_the_legs(rig, &mut out);
    if a.doing != Doing::Ride {
        let palm = |s: usize| out[bone::SIDE[s] + bone::HAND].at(rig.side_point(s, point::PALM));
        let swing = (a.phase * TAU + 0.4).sin() * 0.13 * a.pace;
        (out[UMBRELLA], out[HANDBAG]) = (
            Joint { q: umbrella_turn(wander(a.seed, 61, a.time, 3.0, 1.5)), t: palm(1) },
            Joint { q: lean(swing), t: palm(0) },
        );
        return out;
    }
    // Wheels and cranks turn about their own axles, forward.
    let spin = |c: Vec3, a: f32| {
        let q = Quat::from_rotation_z(-a);
        Joint { q, t: c - q * c }
    };
    let f = a.bike;
    out[FRONT_WHEEL] = spin(Vec3::new(BIKE_AXLE.0 * f, BIKE_AXLE.1 * f, 0.0), a.phase * TAU * 2.0);
    out[BACK_WHEEL] = spin(Vec3::new(-BIKE_AXLE.0 * f, BIKE_AXLE.1 * f, 0.0), a.phase * TAU * 2.0);
    out[CRANK] = spin(BIKE_BRACKET, a.phase * TAU);
    out
}

/// How [`LEAD`] and [`TAIL`] go in a pose: as the thigh of their side does,
/// but as far ahead as the leading one, as far back as the trailing one (less
/// on the other side, where the cloth hangs over from it).
fn around_the_legs(rig: &Rig, pose: &mut Bones) {
    let legs = [0, 1].map(|s| {
        let (hip, thigh) = (rig.side(s, bone::THIGH), pose[bone::SIDE[s] + bone::THIGH]);
        let along = rig.side(s, bone::SHIN) - hip;
        let swung = |d: Vec3| (d.x.atan2(-d.y), d.z.atan2(d.truncate().length()));
        let (was, is) = (swung(along), swung(thigh.q * along));
        (hip, thigh.at(hip), is.0 - was.0, is.1 - was.1)
    });
    for (s, (hip, at, own, out)) in legs.into_iter().enumerate() {
        for (slot, far) in [(LEAD[s], legs[0].2.max(legs[1].2)), (TAIL[s], legs[0].2.min(legs[1].2))] {
            let q = Quat::from_rotation_z(own + (far - own) * 0.75) * Quat::from_rotation_x(-out);
            pose[slot] = Joint { q, t: at - q * hip };
        }
    }
}

/// The turn and the move a rig channel makes of the bones, as the shader
/// blends them (dual quaternions, so a bent joint keeps its volume).
fn blended(aux: [f32; 2], bones: &Duals) -> (Quat, Vec3) {
    let (b, w, _) = unpack_aux(aux);
    let first = Quat::from_array(bones[b[0]][0]);
    let (mut r, mut d) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
    for (i, w) in b.iter().zip(w) {
        let (q, e) = (Quat::from_array(bones[*i][0]), Quat::from_array(bones[*i][1]));
        let w = if q.dot(first) < 0.0 { -w } else { w };
        r = r + q * w;
        d = d + e * w;
    }
    let len = 1.0 / r.length().max(1e-6);
    let (r, d) = (r * len, d * len);
    let (rv, dv) = (Vec3::new(r.x, r.y, r.z), Vec3::new(d.x, d.y, d.z));
    (r, 2.0 * (dv * r.w - rv * d.w + rv.cross(dv)))
}

/// Bones as dual quaternions ([`Joint::dual`]).
pub type Duals = [[[f32; 4]; 2]; SLOTS];

/// A point and a normal posed by their rig channel.
pub fn pose_vertex(p: Vec3, n: Vec3, aux: [f32; 2], bones: &Duals) -> (Vec3, Vec3) {
    let (q, t) = blended(aux, bones);
    (q * p + t, q * n)
}

/// Where a posed point and normal were drawn: [`pose_vertex`] the other way.
pub fn unpose_vertex(p: Vec3, n: Vec3, aux: [f32; 2], bones: &Duals) -> (Vec3, Vec3) {
    let (q, t) = blended(aux, bones);
    let q = q.inverse();
    (q * (p - t), q * n)
}

/// What someone rests on who does not stand: what they do there, and how high
/// it is.
pub fn resting(s: Stance) -> Option<(Doing, f32)> {
    match s {
        Stance::Bench => Some((Doing::Bench, BENCH_SEAT)),
        Stance::Levers => Some((Doing::Levers, BENCH_SEAT)),
        Stance::Ground => Some((Doing::Ground, 0.0)),
        Stance::Lie => Some((Doing::Lie, 0.0)),
        Stance::Up | Stance::Hose(_) | Stance::Panel | Stance::Swim | Stance::Cheer | Stance::Kneel | Stance::Astride | Stance::Haul => None,
    }
}

/// Whatever of someone who sits or lies would hang below where they rest
/// (`on`) lies pressed flat on it: the backs of tops, a coat, a skirt.
pub fn press(m: &mut MeshData, rig: &Rig, doing: Doing, on: f32) {
    let act = Act { doing, ..Act::default() };
    let dual = bones(rig, &act).map(|b| b.dual());
    // (Shins and feet are before the seat.)
    let before = |b: usize| bone::SIDE.iter().any(|s| (s + bone::SHIN..=s + bone::TOES).contains(&b));
    for (i, aux) in m.aux.iter().enumerate() {
        let (b, w, _) = unpack_aux(*aux);
        if b.iter().zip(w).any(|(b, w)| before(*b) && w > 0.3) {
            continue;
        }
        let (p, n) = pose_vertex(m.positions[i].into(), Vec3::Y, *aux, &dual);
        if p.y < on {
            // (What was lower still is, by a little.)
            m.positions[i] = unpose_vertex(Vec3::new(p.x, on + (p.y - on) * 0.08, p.z), n, *aux, &dual).0.into();
        }
    }
}

/// How far at most a hand is off its grip or a foot off its peg: arms and legs
/// too short for a saddle do not reach.
pub fn misses(rig: &Rig, a: &Act, on: &Saddle) -> f32 {
    let b = bones(rig, a);
    let one = |s: usize| {
        let side = Vec3::new(1.0, 1.0, out(s));
        let palm = b[bone::SIDE[s] + bone::HAND].at(rig.side_point(s, point::PALM));
        let ball = b[bone::SIDE[s] + bone::FOOT].at(rig.side(s, bone::TOES) * Vec3::new(1.0, 0.0, 1.0));
        palm.distance(on.grip * side).max(ball.distance(on.peg * side))
    };
    one(0).max(one(1))
}

/// How far someone's hip joints are over what they sit on.
pub fn over_a_seat(rig: &Rig) -> f32 {
    Poser::new(rig).seat(ON_A_BENCH)
}

/// How far someone's shoulders are from holding the wheel, beyond what their
/// arms reach.
pub fn short_of(rig: &Rig, a: &Act, w: &Wheel) -> f32 {
    let b = bones(rig, a);
    let lacks = |s: usize| {
        let j = |k: usize| rig.side(s, k);
        let arm = j(bone::UPPER_ARM).distance(j(bone::FOREARM)) + j(bone::FOREARM).distance(j(bone::HAND)) + j(bone::HAND).distance(rig.side_point(s, point::PALM)) * 0.7;
        b[bone::SIDE[s] + bone::UPPER_ARM].at(j(bone::UPPER_ARM)).distance(w.rim(w.grip(s))) - arm * 0.985
    };
    lacks(0).max(lacks(1)).max(0.0)
}

/// A mesh posed for good that keeps its rig channel, for what each vertex is
/// made of: right with bones that do nothing.
pub fn settle(m: &mut MeshData, bones: &Bones) {
    let made_of = m.aux.clone();
    bake(m, bones);
    m.aux = made_of;
}

/// A mesh posed for good; its rig channel is dropped.
pub fn bake(m: &mut MeshData, bones: &Bones) {
    let dual = bones.map(|b| b.dual());
    for i in 0..m.positions.len() {
        let aux = m.aux.get(i).copied().unwrap_or([0.0; 2]);
        let (p, n) = pose_vertex(m.positions[i].into(), m.normals[i].into(), aux, &dual);
        m.positions[i] = p.into();
        m.normals[i] = n.normalize_or(Vec3::Y).into();
    }
    m.aux.clear();
}
