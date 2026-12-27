//! [r34-offroad] The military base drawn (`nd_sim::military`): a chain-link
//! fence with barbed wire round the whole footprint and watchtowers at its
//! corners, the guarded gate (a guardhouse, a barrier arm, a chicane of
//! concrete blocks), the headquarters, barracks blocks and the mess, the
//! motor pool's hardstanding with its olive lorries and 4x4s in rows and
//! the workshop sheds, arched hangars, the helipad apron with a Chinook on
//! each free pad (rotors still), the parade ground, the fuel tanks behind
//! their bund, inner roads and floodlights. Story-neutral and gritty:
//! concrete, drab olive and stained steel, no insignia.
//!
//! The ground and buildings are one batch of meshes made again only when
//! the base changes (its step, place or pad height); the motor pool's
//! vehicles are two shared meshes set in every bay, shown while home; the
//! Chinooks are entities, the ones up on a flyover moved every frame from
//! `nd_sim::military::Flight::pose`.

use super::*;
use nd_sim::military::{Base, PartKind};

#[derive(Component)]
pub(super) struct BaseTag;

#[derive(Resource, Default)]
pub(super) struct BaseRender {
    key: u64,
    ents: Vec<Entity>,
    /// A Chinook per pad: body, front rotor, rear rotor.
    helis: Vec<[Entity; 3]>,
    meshes: Option<(Handle<Mesh>, Handle<Mesh>, Handle<StandardMaterial>)>,
    /// The motor pool's vehicles: per bay its entities (one per surface),
    /// shown while its vehicle is home (`World::base_vehicles_home`).
    bays: Vec<Vec<Entity>>,
    /// The lorry's and the 4x4's meshes by surface, made with the base.
    bay_meshes: Option<[Vec<(Surface, Handle<Mesh>)>; 2]>,
}

const OLIVE: [f32; 4] = [0.2, 0.22, 0.14, 1.0];
const OLIVE_DARK: [f32; 4] = [0.13, 0.145, 0.095, 1.0];
const CANVAS: [f32; 4] = [0.26, 0.26, 0.17, 1.0];
const TYRE: [f32; 4] = [0.035, 0.035, 0.04, 1.0];
const CONCRETE: [f32; 4] = [0.46, 0.45, 0.42, 1.0];
const CONCRETE_DARK: [f32; 4] = [0.33, 0.32, 0.3, 1.0];
const TARMAC: [f32; 4] = [0.17, 0.17, 0.17, 1.0];
const WHITE: [f32; 4] = [0.7, 0.7, 0.68, 1.0];
const RED: [f32; 4] = [0.6, 0.08, 0.06, 1.0];
const STEEL: [f32; 4] = [0.36, 0.37, 0.36, 1.0];
const RUSTY: [f32; 4] = [0.34, 0.24, 0.17, 1.0];
const FENCE: [f32; 4] = [0.2, 0.21, 0.21, 1.0];
const WINDOW: [f32; 4] = [0.08, 0.1, 0.12, 1.0];
const FLOOD: [f32; 4] = [4.2, 3.9, 3.0, 1.0];
const LAMP_AMBER: [f32; 4] = [3.6, 1.7, 0.3, 1.0];
/// Storey height of the base's buildings (m).
const STOREY: f32 = 3.3;

/// Builds in the base's own frame (x along the street, y back from the
/// gate, h up from its pad).
struct Frame<'a> {
    b: &'a Base,
    h: f32,
    yaw: f32,
}

impl Frame<'_> {
    fn p(&self, x: f32, y: f32) -> SVec2 {
        self.b.world(SVec2::new(x, y))
    }
    fn v(&self, x: f32, y: f32, h: f32) -> Vec3 {
        let p = self.p(x, y);
        Vec3::new(p.x, self.h + h, p.y)
    }
    /// A flat rectangle centred at (x, y), `sx` along by `sy` back.
    fn flat(&self, m: &mut MeshData, x: f32, y: f32, sx: f32, sy: f32, h: f32, c: [f32; 4]) {
        let (hx, hy) = (sx * 0.5, sy * 0.5);
        m.ground_polygon(&[self.p(x - hx, y - hy), self.p(x + hx, y - hy), self.p(x + hx, y + hy), self.p(x - hx, y + hy)], self.h + h, c);
    }
    /// A box from `h0` up: `sx` along, `sy` back, `sz` high.
    fn bx(&self, m: &mut MeshData, x: f32, y: f32, h0: f32, sx: f32, sy: f32, sz: f32, c: [f32; 4]) {
        m.boxed(self.v(x, y, h0 + sz * 0.5), Vec3::new(sx, sz, sy), self.yaw, c);
    }
    /// A box turned `turn` radians from the frame.
    fn bx_turned(&self, m: &mut MeshData, x: f32, y: f32, h0: f32, sx: f32, sy: f32, sz: f32, turn: f32, c: [f32; 4]) {
        m.boxed(self.v(x, y, h0 + sz * 0.5), Vec3::new(sx, sz, sy), self.yaw + turn, c);
    }
}

/// The base's ground, fence and buildings (the vehicles home are drawn
/// apart, `bay_vehicle`).
/// `ground`: its corners in its own frame, those of its lot: a street widened
/// along a side has taken a strip there.
fn base_geometry(b: &Base, ground: (SVec2, SVec2), h: f32, pal: &nd_procgen::Palette) -> Geometry {
    let f = Frame { b, h, yaw: b.along.y.atan2(b.along.x) };
    let mut g = Geometry::default();
    let (lo, hi) = ground;
    let (middle, size, gate) = ((lo + hi) * 0.5, hi - lo, lo.y);
    let s = |k: f32| (k * 1000.0) as u64;
    let mut rng = nd_sim::rng_for(s(b.front.x) ^ s(b.front.y), b.step as u64);
    use rand::Rng;
    // The ground: worn grass and packed earth, the inner roads.
    let worn = [pal.foliage_dry[0] * 0.6 + pal.dirt[0] * 0.4, pal.foliage_dry[1] * 0.6 + pal.dirt[1] * 0.4, pal.foliage_dry[2] * 0.6 + pal.dirt[2] * 0.4, 1.0];
    f.flat(g.part(Surface::Dirt), middle.x, middle.y, size.x, size.y, 0.03, worn);
    f.flat(g.part(Surface::Asphalt), 0.0, middle.y, 8.0, size.y - 6.0, 0.05, TARMAC);
    f.flat(g.part(Surface::Asphalt), middle.x, b.size().1 - 62.0, size.x - 30.0, 8.0, 0.05, TARMAC);
    f.flat(g.part(Surface::Asphalt), middle.x, 22.0, size.x - 30.0, 7.0, 0.05, TARMAC);
    // The fence: posts every 3 m, chain-link panels, a barbed-wire top,
    // floodlights every 60 m; left open at the gate.
    let fence = |g: &mut Geometry, x0: f32, y0: f32, x1: f32, y1: f32| {
        let (a, bb) = (SVec2::new(x0, y0), SVec2::new(x1, y1));
        let len = a.distance(bb);
        let n = (len / 3.0).ceil().max(1.0) as usize;
        let d = (bb - a) / len;
        let turn = d.y.atan2(d.x);
        for i in 0..=n {
            let p = a + d * (len * i as f32 / n as f32);
            if p.y < gate + 1.5 && p.x.abs() < 9.0 {
                continue;
            }
            f.bx(g.part(Surface::Metal), p.x, p.y, 0.0, 0.08, 0.08, 2.9, STEEL);
            if i % 20 == 10 {
                f.bx(g.part(Surface::Metal), p.x, p.y, 0.0, 0.18, 0.18, 7.0, STEEL);
                f.bx(g.part(Surface::Glow), p.x, p.y, 7.0, 0.7, 0.5, 0.3, FLOOD);
            }
        }
        // Panels between the posts, but not across the gate.
        let mut t = 0.0;
        while t < len {
            let t1 = (t + 3.0).min(len);
            let (p0, p1) = (a + d * t, a + d * t1);
            let mid = (p0 + p1) * 0.5;
            if !(mid.y < gate + 1.5 && mid.x.abs() < 9.0) {
                f.bx_turned(g.part(Surface::Metal), mid.x, mid.y, 0.05, t1 - t, 0.03, 2.4, turn, FENCE);
                f.bx_turned(g.part(Surface::Metal), mid.x, mid.y, 2.6, t1 - t, 0.06, 0.06, turn, RUSTY);
                f.bx_turned(g.part(Surface::Metal), mid.x, mid.y, 2.85, t1 - t, 0.06, 0.06, turn, RUSTY);
            }
            t = t1;
        }
    };
    let (a, c) = (lo + 1.0, hi - 1.0);
    fence(&mut g, a.x, a.y, c.x, a.y);
    fence(&mut g, c.x, a.y, c.x, c.y);
    fence(&mut g, c.x, c.y, a.x, c.y);
    fence(&mut g, a.x, c.y, a.x, a.y);
    for part in b.layout() {
        // (The gate and the watchtowers go with the fence.)
        let inside = part.size * 0.5 + 2.0;
        let at = if matches!(part.kind, PartKind::Gate | PartKind::Tower) { part.at.clamp(lo + inside, hi - inside) } else { part.at };
        let (x, y, sx, sy) = (at.x, at.y, part.size.x, part.size.y);
        let tall = part.floors as f32 * STOREY;
        match part.kind {
            PartKind::Gate => {
                // The guardhouse on the right of the way in, a barrier arm
                // across it, concrete blocks staggered in a chicane.
                f.bx(g.part(Surface::Concrete), x + 7.5, y, 0.0, 5.0, 4.0, 3.0, CONCRETE);
                f.bx(g.part(Surface::Concrete), x + 7.5, y, 3.0, 5.6, 4.6, 0.3, CONCRETE_DARK);
                f.bx(g.part(Surface::Glass), x + 7.5, y - 2.02, 1.1, 3.6, 0.05, 1.2, WINDOW);
                f.bx(g.part(Surface::Glow), x + 7.5, y - 2.4, 3.4, 0.4, 0.2, 0.2, LAMP_AMBER);
                for k in 0..6 {
                    let c = if k % 2 == 0 { RED } else { WHITE };
                    f.bx(g.part(Surface::Matte), x + 4.2 - 1.4 * k as f32, y - 3.0, 0.95, 1.4, 0.12, 0.12, c);
                }
                f.bx(g.part(Surface::Concrete), x + 4.6, y - 3.0, 0.0, 0.5, 0.5, 1.1, CONCRETE_DARK);
                for (bx_, by_) in [(-3.0, y + 6.0), (3.0, y + 11.0), (-3.0, y + 16.0)] {
                    f.bx(g.part(Surface::Concrete), bx_, by_, 0.0, 4.0, 0.9, 1.0, CONCRETE);
                }
                // A plain sign board by the gate: no badge, no name.
                f.bx(g.part(Surface::Matte), x - 8.0, y - 4.0, 0.0, 0.15, 0.15, 1.6, STEEL);
                f.bx(g.part(Surface::Matte), x - 8.0, y - 4.0, 1.6, 3.0, 0.1, 1.2, OLIVE_DARK);
            }
            PartKind::Offices | PartKind::Barracks | PartKind::Mess => {
                let (wall, roof) = match part.kind {
                    PartKind::Offices => ([0.52, 0.5, 0.45, 1.0], CONCRETE_DARK),
                    PartKind::Barracks => ([0.55, 0.5, 0.41, 1.0], [0.3, 0.27, 0.24, 1.0]),
                    _ => ([0.44, 0.45, 0.4, 1.0], STEEL),
                };
                let surf = if part.kind == PartKind::Barracks { Surface::WornPlaster } else { Surface::WornConcrete };
                f.bx(g.part(surf), x, y, 0.0, sx, sy, tall, wall);
                f.bx(g.part(Surface::Concrete), x, y, tall, sx + 0.4, sy + 0.4, 0.35, roof);
                // Window bands on both long faces, a door in the middle.
                for k in 0..part.floors {
                    let wh = 0.9 + k as f32 * STOREY;
                    for side in [-1.0f32, 1.0] {
                        f.bx(g.part(Surface::Glass), x, y + side * (sy * 0.5 + 0.02), wh, sx - 3.0, 0.04, 1.3, WINDOW);
                    }
                }
                f.bx(g.part(Surface::Matte), x, y - sy * 0.5 - 0.05, 0.0, 2.2, 0.1, 2.4, OLIVE_DARK);
                // Rooftop plant and aerials.
                f.bx(g.part(Surface::Metal), x - sx * 0.25, y, tall + 0.35, 3.0, 2.0, 1.4, STEEL);
                if part.kind == PartKind::Offices {
                    f.bx(g.part(Surface::Metal), x + sx * 0.3, y, tall + 0.35, 0.12, 0.12, 9.0, STEEL);
                    f.bx(g.part(Surface::Glow), x + sx * 0.3, y, tall + 9.4, 0.3, 0.3, 0.3, [4.0, 0.3, 0.2, 1.0]);
                }
            }
            PartKind::MotorPool => {
                f.flat(g.part(Surface::WornAsphalt), x, y, sx, sy, 0.06, [0.2, 0.2, 0.19, 1.0]);
                // Bay lines.
                let mut lx = x - sx * 0.5 + 2.75;
                while lx < x + sx * 0.5 - 2.0 {
                    f.flat(g.part(Surface::Paint), lx, y, 0.12, sy - 4.0, 0.075, [0.7, 0.68, 0.5, 1.0]);
                    lx += 4.5;
                }
            }
            PartKind::Workshop => {
                f.bx(g.part(Surface::WornMetal), x, y, 0.0, sx, sy, 6.5, [0.32, 0.33, 0.3, 1.0]);
                f.bx(g.part(Surface::Metal), x, y, 6.5, sx + 0.3, sy + 0.3, 0.3, RUSTY);
                let doors = (sx / 9.0).floor().max(1.0) as usize;
                for k in 0..doors {
                    let dx = x - sx * 0.5 + (k as f32 + 0.5) * sx / doors as f32;
                    f.bx(g.part(Surface::Metal), dx, y - sy * 0.5 - 0.04, 0.0, 5.0, 0.08, 5.0, [0.18, 0.19, 0.18, 1.0]);
                }
            }
            PartKind::Hangar => {
                // A low arch: the roof in eight facets from wall to wall.
                let (len, half, rise, wall) = (sy, sx * 0.5, 9.0, 3.0);
                let n = 8;
                for k in 0..n {
                    let a0 = std::f32::consts::PI * k as f32 / n as f32;
                    let a1 = std::f32::consts::PI * (k + 1) as f32 / n as f32;
                    let (u0, z0) = (-half * a0.cos(), wall + rise * a0.sin());
                    let (u1, z1) = (-half * a1.cos(), wall + rise * a1.sin());
                    let q = [f.v(x + u0, y - len * 0.5, z0), f.v(x + u1, y - len * 0.5, z1), f.v(x + u1, y + len * 0.5, z1), f.v(x + u0, y + len * 0.5, z0)];
                    let mid = (a0 + a1) * 0.5;
                    let out = f.b.along * (-mid.cos()) * 1.0;
                    g.part(Surface::WornMetal).quad_facing(q, Vec3::new(out.x, mid.sin(), out.y).normalize_or_zero(), [0.38, 0.39, 0.36, 1.0]);
                }
                f.bx(g.part(Surface::WornMetal), x - half + 0.1, y, 0.0, 0.2, len, wall, [0.36, 0.37, 0.34, 1.0]);
                f.bx(g.part(Surface::WornMetal), x + half - 0.1, y, 0.0, 0.2, len, wall, [0.36, 0.37, 0.34, 1.0]);
                // Ends: the back wall, the doors on the apron side.
                f.bx(g.part(Surface::Metal), x, y + len * 0.5, 0.0, sx, 0.2, wall + rise * 0.9, [0.3, 0.31, 0.29, 1.0]);
                f.bx(g.part(Surface::Metal), x, y - len * 0.5, 0.0, sx * 0.86, 0.2, wall + rise * 0.8, [0.22, 0.23, 0.21, 1.0]);
            }
            PartKind::Helipad => {
                f.flat(g.part(Surface::Concrete), x, y, sx + 8.0, sy + 8.0, 0.055, CONCRETE_DARK);
                f.flat(g.part(Surface::Concrete), x, y, sx, sy, 0.06, CONCRETE);
                // The touchdown circle and an H: a heliport's markings.
                let segs = 24;
                for k in 0..segs {
                    let a = std::f32::consts::TAU * k as f32 / segs as f32;
                    let r = sx * 0.4;
                    let c = SVec2::new(x + r * a.cos(), y + r * a.sin());
                    f.bx_turned(g.part(Surface::Paint), c.x, c.y, 0.06, 0.4, r * std::f32::consts::TAU / segs as f32 + 0.3, 0.02, a, WHITE);
                }
                f.flat(g.part(Surface::Paint), x - 3.0, y, 1.0, 9.0, 0.075, WHITE);
                f.flat(g.part(Surface::Paint), x + 3.0, y, 1.0, 9.0, 0.075, WHITE);
                f.flat(g.part(Surface::Paint), x, y, 6.0, 1.0, 0.075, WHITE);
                // Edge lights.
                for (ex, ey) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    f.bx(g.part(Surface::Glow), x + ex * (sx * 0.5 + 2.0), y + ey * (sy * 0.5 + 2.0), 0.0, 0.3, 0.3, 0.35, LAMP_AMBER);
                }
            }
            PartKind::Parade => {
                f.flat(g.part(Surface::WornAsphalt), x, y, sx, sy, 0.055, [0.24, 0.24, 0.23, 1.0]);
                for (dx, dy, lx, ly) in [(0.0, -sy * 0.5, sx, 0.3), (0.0, sy * 0.5, sx, 0.3), (-sx * 0.5, 0.0, 0.3, sy), (sx * 0.5, 0.0, 0.3, sy)] {
                    f.flat(g.part(Surface::Paint), x + dx, y + dy, lx, ly, 0.07, WHITE);
                }
                f.bx(g.part(Surface::Metal), x, y + sy * 0.5 + 3.0, 0.0, 0.18, 0.18, 12.0, STEEL);
            }
            PartKind::Fuel => {
                f.bx(g.part(Surface::Concrete), x, y, 0.0, sx + 4.0, sy + 4.0, 0.9, CONCRETE_DARK);
                for k in 0..3 {
                    let tx = x - sx * 0.5 + 5.0 + 10.0 * k as f32;
                    f.bx(g.part(Surface::Metal), tx, y, 0.9, 7.0, 7.0, 6.0, [0.5, 0.5, 0.46, 1.0]);
                    f.bx_turned(g.part(Surface::Metal), tx, y, 0.9, 7.0, 7.0, 6.0, std::f32::consts::FRAC_PI_4, [0.5, 0.5, 0.46, 1.0]);
                }
            }
            PartKind::Tower => {
                for (lx, ly) in [(-1.3f32, -1.3f32), (1.3, -1.3), (1.3, 1.3), (-1.3, 1.3)] {
                    f.bx(g.part(Surface::Metal), x + lx, y + ly, 0.0, 0.2, 0.2, 7.5, RUSTY);
                }
                f.bx(g.part(Surface::Wood), x, y, 7.5, 3.6, 3.6, 2.4, [0.3, 0.27, 0.2, 1.0]);
                f.bx(g.part(Surface::Glass), x, y, 8.6, 3.65, 3.65, 0.9, WINDOW);
                f.bx(g.part(Surface::Metal), x, y, 9.9, 4.4, 4.4, 0.25, STEEL);
                f.bx(g.part(Surface::Glow), x, y, 10.2, 0.5, 0.5, 0.35, FLOOD);
            }
        }
    }
    // Grit: oil stains on the hardstanding, weeds at the fence.
    if let Some(mp) = b.layout().into_iter().find(|p| p.kind == PartKind::MotorPool) {
        for _ in 0..(mp.size.x * mp.size.y / 220.0) as usize {
            let (x, y) = (mp.at.x + rng.random_range(-0.45..0.45) * mp.size.x, mp.at.y + rng.random_range(-0.45..0.45) * mp.size.y);
            f.flat(g.part(Surface::WornAsphalt), x, y, rng.random_range(0.8..2.4), rng.random_range(0.6..1.8), 0.07, [0.08, 0.08, 0.075, 1.0]);
        }
    }
    g
}

/// A motor-pool vehicle about its bay's point (y up from the ground),
/// facing `yaw` (the bays' heading, as `MeshData::boxed` turns): a lorry,
/// or a utility 4x4. Drawn once per base and set in each bay by its
/// translation.
fn bay_vehicle(lorry: bool, yaw: f32) -> Geometry {
    let mut g = Geometry::default();
    let (s, c) = yaw.sin_cos();
    let mut part = |dx: f32, dy: f32, h0: f32, sx: f32, sy: f32, sz: f32, col: [f32; 4], surf: Surface| {
        g.part(surf).boxed(Vec3::new(dx * c - dy * s, h0 + sz * 0.5, dx * s + dy * c), Vec3::new(sx, sz, sy), yaw, col);
    };
    if lorry {
        // Cab, bed with a canvas tilt, six wheels.
        part(3.6, 0.0, 0.7, 2.2, 2.45, 2.2, OLIVE, Surface::Matte);
        part(4.55, 0.0, 1.7, 0.08, 2.0, 0.8, WINDOW, Surface::Glass);
        part(-1.2, 0.0, 1.05, 6.6, 2.5, 0.25, OLIVE_DARK, Surface::Matte);
        part(-1.2, 0.0, 1.3, 6.4, 2.45, 2.0, CANVAS, Surface::Tarp);
        for wx in [3.4f32, -0.6, -2.4] {
            for wy in [-1.1f32, 1.1] {
                part(wx, wy, 0.0, 1.05, 0.45, 1.05, TYRE, Surface::Matte);
            }
        }
    } else {
        // A utility 4x4: body, cabin, a spare wheel, a roof rack.
        part(0.0, 0.0, 0.45, 4.7, 2.0, 1.0, OLIVE, Surface::Matte);
        part(-0.4, 0.0, 1.45, 2.8, 1.9, 0.75, OLIVE, Surface::Matte);
        part(1.0, 0.0, 1.5, 0.06, 1.8, 0.6, WINDOW, Surface::Glass);
        part(-0.4, 0.0, 2.2, 2.4, 1.6, 0.08, OLIVE_DARK, Surface::Metal);
        part(-2.45, 0.0, 0.9, 0.2, 0.8, 0.8, TYRE, Surface::Matte);
        for wx in [1.5f32, -1.5] {
            for wy in [-0.95f32, 0.95] {
                part(wx, wy, 0.0, 0.85, 0.35, 0.85, TYRE, Surface::Matte);
            }
        }
    }
    g
}

/// Draw the base, its parked Chinooks and the ones up.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_military(
    mut commands: Commands,
    sim: Res<Sim>,
    mats: Res<Materials>,
    assets: Res<GameAssets>,
    clock: Res<super::climate::SceneClock>,
    mut state: ResMut<BaseRender>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(&mut Transform, &mut Visibility), With<BaseTag>>,
) {
    let _t = crate::frame_stats::span("sync_military");
    let w = &sim.world;
    let st = &mut *state;
    let Some(b) = w.military.base.as_ref() else {
        if !st.ents.is_empty() || !st.helis.is_empty() || !st.bays.is_empty() {
            for e in st.ents.drain(..).chain(st.helis.drain(..).flatten()).chain(st.bays.drain(..).flatten()) {
                commands.entity(e).despawn();
            }
            st.key = 0;
        }
        return;
    };
    let pad_h = b.lot.map(|l| w.lot_pad(l)).unwrap_or(0.0);
    let corners = b.lot.and_then(|l| w.lots.get(l)).map_or_else(|| b.corners(), |l| l.corners);
    let ground = nd_sim::geom::bounds(&corners.map(|c| b.local(c)));
    let open = b.building.is_some_and(|x| w.buildings.get(x).is_some_and(|y| y.operating()));
    let key = {
        let mut h = DefaultHasher::new();
        (b.step, [b.front, ground.0, ground.1].map(|p| (p.x.to_bits(), p.y.to_bits())), pad_h.to_bits(), open, b.lot).hash(&mut h);
        h.finish() | 1
    };
    if st.key != key || sim.full_rebuild {
        for e in st.ents.drain(..).chain(st.bays.drain(..).flatten()) {
            commands.entity(e).despawn();
        }
        let g = base_geometry(b, ground, pad_h, &assets.palette);
        for (s, m) in g.iter() {
            if m.is_empty() {
                continue;
            }
            let mut e = commands.spawn((Mesh3d(meshes.add(super::shared_mesh(m, !s.is_glow()))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, Visibility::Visible, BaseTag));
            shadows_of(&mut e, s);
            if matches!(s, Surface::Asphalt | Surface::WornAsphalt | Surface::Dirt | Surface::Concrete) {
                e.insert(NotShadowCaster);
            }
            st.ents.push(e.id());
        }
        // The motor pool's bays: a vehicle set in each, shown below while
        // it is home.
        let bays = b.bays();
        let yaw = bays.first().map_or(0.0, |(_, h)| *h);
        let kinds = st.bay_meshes.insert([true, false].map(|lorry| bay_vehicle(lorry, yaw).iter().map(|(s, m)| (s, meshes.add(super::shared_mesh(m, true)))).collect()));
        for (i, (p, _)) in bays.into_iter().enumerate() {
            let set = &kinds[if nd_sim::military::bay_holds_lorry(i) { 0 } else { 1 }];
            let tf = Transform::from_xyz(p.x, pad_h, p.y);
            st.bays.push(set.iter().map(|(s, m)| commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(mats.surface(*s)), tf, Visibility::Hidden, BaseTag)).id()).collect());
        }
        st.key = key;
    }
    // Each bay's vehicle shown while it is home (no rebuild as they come
    // and go).
    let home = w.base_vehicles_home();
    for (i, ents) in st.bays.iter().enumerate() {
        let want = if i < home { Visibility::Visible } else { Visibility::Hidden };
        for e in ents {
            if let Ok((_, mut v)) = q.get_mut(*e) {
                v.set_if_neq(want);
            }
        }
    }
    // The Chinooks: one entity set per pad, posed on the pad or up.
    let (body, rotor, blade) = st.meshes.get_or_insert_with(|| {
        let blade = materials.add(StandardMaterial { base_color: Color::linear_rgb(0.035, 0.036, 0.04), perceptual_roughness: 0.55, metallic: 0.2, ..default() });
        (meshes.add(shared_mesh(&super::airlift::chinook_mesh(), true)), meshes.add(shared_mesh(&super::airlift::rotor_mesh(), true)), blade)
    }).clone();
    let pads = b.pads();
    while st.helis.len() < pads.len() {
        let panel = mats.surface(Surface::Panel);
        st.helis.push([
            commands.spawn((Mesh3d(body.clone()), MeshMaterial3d(panel), super::offstage(), Visibility::Hidden, BaseTag)).id(),
            commands.spawn((Mesh3d(rotor.clone()), MeshMaterial3d(blade.clone()), super::offstage(), Visibility::Hidden, NotShadowCaster, BaseTag)).id(),
            commands.spawn((Mesh3d(rotor.clone()), MeshMaterial3d(blade.clone()), super::offstage(), Visibility::Hidden, NotShadowCaster, BaseTag)).id(),
        ]);
    }
    let parked: HashSet<usize> = w.parked_chinooks().into_iter().map(|(k, _)| k).collect();
    let tick = w.clock.tick;
    let f = sim.frac();
    let spin = clock.t * super::airlift::ROTOR_RATE;
    // The pads face the base's back fence: parked noses along the street.
    let park_heading = b.along.y.atan2(b.along.x);
    for (k, ents) in st.helis.iter().enumerate() {
        let pad = pads.get(k).copied();
        let flight = b.flights.iter().find(|fl| fl.pad as usize == k && tick < fl.end_tick());
        let pose = match (pad, flight) {
            (Some(p), Some(fl)) => {
                let (pos, up, heading, done) = fl.pose(p, tick, f);
                (!done).then_some((pos, pad_h + up, heading, true))
            }
            (Some(p), None) if parked.contains(&k) && open => Some((p, pad_h, park_heading, false)),
            _ => None,
        };
        let Some((pos, y, heading, flying)) = pose else {
            for e in ents {
                if let Ok((_, mut v)) = q.get_mut(*e) {
                    v.set_if_neq(Visibility::Hidden);
                }
            }
            continue;
        };
        let yaw = Quat::from_rotation_y(-heading);
        let at = Vec3::new(pos.x, y + 0.06, pos.y);
        let along = Vec3::new(heading.cos(), 0.0, heading.sin());
        let (front, back) = if flying { super::airlift::rotor_angles(spin) } else { (0.35, 0.35 + std::f32::consts::FRAC_PI_3) };
        let hubs = super::airlift::HUBS;
        let poses = [
            (at, yaw),
            (at + along * hubs[0] + Vec3::Y * super::airlift::HUB_Y, yaw * Quat::from_rotation_y(front)),
            (at + along * hubs[1] + Vec3::Y * (super::airlift::HUB_Y + super::airlift::REAR_LIFT), yaw * Quat::from_rotation_y(back)),
        ];
        for (i, e) in ents.iter().enumerate() {
            if let Ok((mut tf, mut v)) = q.get_mut(*e) {
                tf.translation = poses[i].0;
                tf.rotation = poses[i].1;
                tf.scale = Vec3::ONE;
                v.set_if_neq(Visibility::Visible);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r46-tables] The fence leaves the gate open, wherever the gate side
    /// stands (it was tested against the very line the fence ran on, and the
    /// chain-link ran across the road into the base).
    #[test]
    fn the_fence_is_open_at_the_gate() {
        let b = Base::new("Camp Test".into(), SVec2::ZERO, SVec2::X, 0);
        let (w, d) = b.size();
        for back in [0.0f32, 4.1] {
            let g = base_geometry(&b, (SVec2::new(-w * 0.5, back), SVec2::new(w * 0.5, d)), 0.0, &nd_procgen::Palette::default());
            let fence = g.get(Surface::Metal);
            let on_front: Vec<f32> = fence.positions.iter().map(|p| (b.local(SVec2::new(p[0], p[2])), p[1])).filter(|(p, h)| (p.y - back - 1.0).abs() < 0.3 && *h < 3.0).map(|(p, _)| p.x).collect();
            assert!(on_front.iter().any(|x| *x > 20.0) && on_front.iter().any(|x| *x < -20.0), "a fence on both sides of the gate");
            assert!(on_front.iter().all(|x| x.abs() > 7.0), "the fence runs across the gate");
        }
    }

    /// A street widened along a side takes its strip from all of it: ground, fence and
    /// watchtowers. (They stood on its sidewalk and in its lanes.)
    #[test]
    fn the_base_keeps_to_its_lot() {
        for step in 1..=4 {
            let b = Base { step, ..Base::new("Camp Test".into(), SVec2::ZERO, SVec2::X, 0) };
            let (w, d) = b.size();
            for took in [[0.0f32; 4], [7.0, 0.0, 0.0, 0.0], [0.0, 7.0, 0.0, 0.0], [0.0, 0.0, 10.5, 0.0], [10.5; 4]] {
                let (lo, hi) = (SVec2::new(took[0] - w * 0.5, took[1]), SVec2::new(w * 0.5 - took[2], d - took[3]));
                let g = base_geometry(&b, (lo, hi), 0.0, &nd_procgen::Palette::default());
                for (s, m) in g.iter() {
                    for p in m.positions.iter().map(|p| b.local(SVec2::new(p[0], p[2]))) {
                        assert!(p.cmpge(lo - 0.01).all() && p.cmple(hi + 0.01).all(), "step {step}, {took:?} taken: {s:?} at {p}, its ground is {lo} to {hi}");
                    }
                }
            }
        }
    }
}
