//! [r19-wild] Wild animals in the open land, by climate and landscape: deer,
//! foxes and rabbits in temperate woods and meadows, monkeys and parrots in
//! the tropics, lizards, coyotes and camels in the desert, elk and hares in
//! the cold, sheep on the lava moss; ducks on the water, gulls over it,
//! songbirds (or parrots, or ravens) wheeling over the woods. Denser in the
//! forests and densest in the preserves (nature parks), shy of the roads and
//! the zoned city. Near the camera only, a capped number, each group
//! wandering round its own home with stops to graze, the birds circling.
//!
//! Drawing only: nothing here touches the simulation. Where a group lives
//! is a hash of a 40 m grid cell, so the same animals are found in the same
//! woods whenever the camera comes back.

use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowReceiver;
use bevy::prelude::*;
use nd_procgen::climate::Flora;
use nd_procgen::terrain::forest::{Cover, ForestField, Site};
use nd_procgen::MeshData;
use nd_sim::{Vec2 as SVec2, World};
use std::collections::HashMap;

use super::ground::NearWays;
use super::mesh_util::shared_mesh;
use super::{Lighting, NatureDetail, RenderStats};
use crate::assets::GameAssets;
use crate::sim::Sim;

/// The grid a group's home is picked on, metres.
const CELL: f32 = 40.0;
/// How far round the camera's ground point animals live, metres.
const REACH: f32 = 340.0;
/// Re-plan the groups once the camera's ground point moves this far.
const REPLAN: f32 = 50.0;
/// No animals with the camera higher than this over the ground.
const MAX_HEIGHT: f32 = 520.0;
/// Caps: groups, and animals in all.
pub(super) const MAX_GROUPS: usize = 48;
pub(super) const MAX_ANIMALS: usize = 200;
/// Large animals keep this far from any road, small ones half.
const SHY: f32 = 36.0;

/// The animals drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Beast {
    Deer,
    Elk,
    Fox,
    ArcticFox,
    Rabbit,
    Hare,
    Monkey,
    Lizard,
    Coyote,
    Camel,
    Sheep,
    Duck,
    Songbird,
    Parrot,
    Raven,
    Gull,
}

impl Beast {
    pub(super) const ALL: [Beast; 16] = [
        Beast::Deer,
        Beast::Elk,
        Beast::Fox,
        Beast::ArcticFox,
        Beast::Rabbit,
        Beast::Hare,
        Beast::Monkey,
        Beast::Lizard,
        Beast::Coyote,
        Beast::Camel,
        Beast::Sheep,
        Beast::Duck,
        Beast::Songbird,
        Beast::Parrot,
        Beast::Raven,
        Beast::Gull,
    ];

    pub(super) fn flies(self) -> bool {
        matches!(self, Beast::Songbird | Beast::Parrot | Beast::Raven | Beast::Gull)
    }

    fn swims(self) -> bool {
        self == Beast::Duck
    }

    fn small(self) -> bool {
        matches!(self, Beast::Rabbit | Beast::Hare | Beast::Lizard | Beast::Fox | Beast::ArcticFox | Beast::Monkey)
    }

    /// How many in a group, from a 0..1 hash.
    fn group(self, r: f32) -> usize {
        let (lo, hi) = match self {
            Beast::Deer | Beast::Elk => (2, 5),
            Beast::Sheep => (3, 7),
            Beast::Camel => (2, 4),
            Beast::Monkey => (3, 6),
            Beast::Rabbit | Beast::Hare => (2, 4),
            Beast::Lizard => (1, 3),
            Beast::Fox | Beast::ArcticFox | Beast::Coyote => (1, 2),
            Beast::Duck => (3, 6),
            Beast::Songbird | Beast::Parrot => (6, 12),
            Beast::Raven => (3, 6),
            Beast::Gull => (4, 9),
        };
        lo + ((hi - lo + 1) as f32 * r) as usize
    }

    /// (wander radius m, seconds per leg, share of a leg spent moving, speed of a bird's circle).
    fn gait(self) -> (f32, f32, f32) {
        match self {
            Beast::Deer | Beast::Elk => (22.0, 14.0, 0.3),
            Beast::Sheep => (10.0, 16.0, 0.25),
            Beast::Camel => (18.0, 18.0, 0.4),
            Beast::Monkey => (10.0, 6.0, 0.35),
            Beast::Rabbit | Beast::Hare => (7.0, 5.0, 0.2),
            Beast::Lizard => (4.0, 7.0, 0.12),
            Beast::Fox | Beast::ArcticFox | Beast::Coyote => (30.0, 10.0, 0.45),
            Beast::Duck => (6.0, 12.0, 0.6),
            _ => (30.0, 1.0, 1.0),
        }
    }
}

/// The species living at a spot.
pub(super) fn beast_for(flora: Flora, cover: Cover, water: bool, over_water_air: bool, r: f32) -> Beast {
    if water {
        return Beast::Duck;
    }
    if over_water_air {
        return Beast::Gull;
    }
    let wooded = matches!(cover, Cover::Forest | Cover::Grove);
    match flora {
        Flora::Leafy => match (wooded, r) {
            (_, r) if r < 0.14 => Beast::Songbird,
            (true, r) if r < 0.6 => Beast::Deer,
            (true, r) if r < 0.8 => Beast::Fox,
            (true, _) => Beast::Rabbit,
            (false, r) if r < 0.6 => Beast::Rabbit,
            (false, r) if r < 0.8 => Beast::Deer,
            (false, _) => Beast::Fox,
        },
        Flora::Palms => match (wooded, r) {
            (_, r) if r < 0.25 => Beast::Parrot,
            (true, r) if r < 0.75 => Beast::Monkey,
            (_, _) => Beast::Lizard,
        },
        Flora::Dry => match r {
            r if r < 0.12 => Beast::Raven,
            r if r < 0.42 => Beast::Lizard,
            r if r < 0.6 => Beast::Coyote,
            r if r < 0.8 => Beast::Hare,
            _ => Beast::Camel,
        },
        Flora::Conifers => match r {
            r if r < 0.12 => Beast::Raven,
            r if r < 0.5 => Beast::Elk,
            r if r < 0.8 => Beast::Hare,
            _ => Beast::ArcticFox,
        },
        Flora::Moss => match r {
            r if r < 0.15 => Beast::Raven,
            r if r < 0.6 => Beast::Sheep,
            r if r < 0.85 => Beast::Hare,
            _ => Beast::ArcticFox,
        },
    }
}

/// [r19-wild] The outlines of the preserves: the nature parks get the
/// densest forest and the most animals. The hook for r19-nature's nature
/// parks: once that branch is in, [`is_preserve`] answers from its flag.
pub(super) fn preserve_outlines(w: &World) -> Vec<Vec<SVec2>> {
    w.lots.iter().filter(|(id, l)| l.polygon.len() >= 3 && is_preserve(w, *id, l)).map(|(_, l)| l.polygon.clone()).collect()
}

/// [r19-wild] Is a lot a preserve (a nature park)? The one hook for
/// r19-nature's nature parks: everything else is wired already
/// ([`preserve_outlines`] feeds `ForestField::with_preserves` in
/// `ground::spawn_forest` and in [`sync_wildlife`], and the animals' spot
/// test asks this per lot).
///
/// MERGE r19-nature (one line): replace the body with `_l.shore.nature`
/// (and drop the underscores). Nothing else changes: the forest field then
/// reads `PRESERVE_DENSITY` over those lots (it plants it where the land
/// is open; a park lot inside a zone is planted by its own renderer, which
/// can call `nd_procgen::terrain::forest::preserve_spots`), and the animals
/// favour them most (the big ones even near roads). A change of the flag
/// shows on the next road or zone edit (both fields rebuild then).
pub(super) fn is_preserve(_w: &World, _id: nd_sim::LotId, l: &nd_sim::zoning::Lot) -> bool {
    // [r19 merge] Wired: r19-nature's nature parks are the preserves.
    l.shore.nature
}

fn is_park(l: &nd_sim::zoning::Lot) -> bool {
    l.land_use == nd_sim::zoning::LandUse::Park
}

/// One planned group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GroupPlan {
    pub key: u64,
    pub home: SVec2,
    pub beast: Beast,
    pub n: usize,
}

/// What a spot is, as the planner sees it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    /// Forest density there (0 on water or the city).
    pub density: f32,
    /// Signed distance to water.
    pub water: f32,
    /// Can land animals be here (off roads and zones, or in a park).
    pub wild: bool,
    /// In a preserve.
    pub preserve: bool,
    /// In an ordinary park (small animals and birds only).
    pub park: bool,
    /// Far enough from roads for the big animals.
    pub quiet: bool,
}

pub(super) fn h01(a: u64, b: u64) -> f32 {
    use nd_sim::hash::{tenk01, K2, PHI};
    tenk01(a.wrapping_mul(PHI) ^ b.wrapping_mul(K2))
}

fn cell_key(i: i32, j: i32) -> u64 {
    ((i as u32 as u64) << 32) | j as u32 as u64
}

/// The groups living round `at`: one chance per grid cell, weighted by
/// the spot, the lowest hashes kept up to the caps.
pub(super) fn plan_groups(at: SVec2, seed: u64, flora: Flora, spot: &dyn Fn(SVec2) -> Spot) -> Vec<GroupPlan> {
    let r = (REACH / CELL).ceil() as i32;
    let (ci, cj) = ((at.x / CELL).floor() as i32, (at.y / CELL).floor() as i32);
    let mut out: Vec<(f32, GroupPlan)> = Vec::new();
    for j in cj - r..=cj + r {
        for i in ci - r..=ci + r {
            let key = cell_key(i, j);
            let home = SVec2::new((i as f32 + 0.2 + 0.6 * h01(seed ^ key, 1)) * CELL, (j as f32 + 0.2 + 0.6 * h01(seed ^ key, 2)) * CELL);
            if home.distance(at) > REACH {
                continue;
            }
            let roll = h01(seed ^ key, 3);
            // Cheap first: no cell wants more than this.
            if roll > 0.5 {
                continue;
            }
            let s = spot(home);
            let water = s.water < -10.0;
            let shore_air = !water && s.water < 25.0 && s.water > -60.0;
            let chance = if water {
                0.12
            } else if !s.wild {
                0.0
            } else if s.preserve {
                0.5
            } else if s.park {
                0.1
            } else if shore_air && h01(seed ^ key, 7) < 0.25 {
                0.08
            } else {
                0.03 + 0.2 * s.density
            };
            if roll >= chance {
                continue;
            }
            let cover = Cover::of(s.density);
            let mut beast = beast_for(flora, cover, water, shore_air && !s.preserve && h01(seed ^ key, 7) < 0.25, h01(seed ^ key, 4));
            // In a town park, or by a road, only the small and the flying.
            if (s.park && !s.preserve || !s.quiet) && !(beast.small() || beast.flies() || beast.swims()) {
                beast = if flora == Flora::Palms || flora == Flora::Dry { Beast::Lizard } else if flora == Flora::Leafy { Beast::Rabbit } else { Beast::Hare };
            }
            let n = beast.group(h01(seed ^ key, 5));
            // Preserves first, then by hash.
            out.push((roll - if s.preserve { 1.0 } else { 0.0 }, GroupPlan { key, home, beast, n }));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.key.cmp(&b.1.key)));
    let mut total = 0;
    let mut plans = Vec::new();
    for (_, g) in out {
        if plans.len() >= MAX_GROUPS || total + g.n > MAX_ANIMALS {
            continue;
        }
        total += g.n;
        plans.push(g);
    }
    plans
}

// ── meshes ──────────────────────────────────────────────────────────────

fn c4(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// A four-legged body along +x, feet at y = 0: body length, height of
/// the back, colours of the coat and the belly/legs.
fn quadruped(m: &mut MeshData, len: f32, back: f32, girth: f32, coat: [f32; 3], legs: [f32; 3], neck_up: f32) {
    let body_y = back - girth * 0.5;
    m.boxed(Vec3::new(0.0, body_y, 0.0), Vec3::new(len, girth, girth * 0.75), 0.0, c4(coat));
    let leg_w = (girth * 0.18).max(0.04);
    for (x, z) in [(len * 0.38, girth * 0.25), (len * 0.38, -girth * 0.25), (-len * 0.38, girth * 0.25), (-len * 0.38, -girth * 0.25)] {
        m.beam(Vec3::new(x, body_y - girth * 0.3, z), Vec3::new(x, 0.0, z), leg_w, c4(legs));
    }
    let neck_base = Vec3::new(len * 0.45, body_y + girth * 0.2, 0.0);
    let head = neck_base + Vec3::new(len * 0.18, neck_up, 0.0);
    m.beam(neck_base, head, girth * 0.35, c4(coat));
    m.boxed(head + Vec3::new(len * 0.08, 0.0, 0.0), Vec3::new(len * 0.24, girth * 0.4, girth * 0.36), 0.0, c4(coat));
}

fn bird(m: &mut MeshData, span: f32, body: [f32; 3], wing: [f32; 3]) {
    m.boxed(Vec3::ZERO, Vec3::new(span * 0.32, span * 0.1, span * 0.11), 0.0, c4(body));
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(0.02 * span, 0.0, s * 0.05 * span), Vec3::new(-0.12 * span, 0.2 * span, s * 0.5 * span), 0.07 * span, c4(wing));
    }
}

pub(super) fn beast_mesh(b: Beast) -> MeshData {
    let mut m = MeshData::default();
    match b {
        Beast::Deer | Beast::Elk => {
            // [sc-nature] Deer: roe/white-tailed size, back 1.1 m (shoulder
            // 0.8-1.1 m). The taiga's elk is the moose (Alces alces):
            // shoulder 1.7-2.1 m (Smithsonian / ADF&G species profiles); it
            // was drawn at 1.35 x a deer (1.5 m, a wapiti's height).
            let (s, coat) = if b == Beast::Elk { (1.65, [0.22, 0.15, 0.09]) } else { (1.0, [0.42, 0.27, 0.14]) };
            quadruped(&mut m, 1.4 * s, 1.1 * s, 0.55 * s, coat, [0.3, 0.2, 0.12], 0.55 * s);
            // Antlers.
            let top = Vec3::new(1.0 * s, 1.55 * s, 0.0);
            for z in [-1.0f32, 1.0] {
                let tip = top + Vec3::new(-0.1, 0.45 * s, z * 0.35 * s);
                m.beam(top, tip, 0.05 * s, c4([0.55, 0.48, 0.36]));
                m.beam(tip - Vec3::Y * 0.15 * s, tip + Vec3::new(0.2 * s, 0.05, 0.0), 0.04 * s, c4([0.55, 0.48, 0.36]));
            }
        }
        Beast::Camel => {
            quadruped(&mut m, 1.9, 1.9, 0.75, [0.62, 0.48, 0.3], [0.55, 0.42, 0.26], 0.55);
            m.boxed(Vec3::new(-0.1, 2.0, 0.0), Vec3::new(0.7, 0.4, 0.5), 0.0, c4([0.6, 0.46, 0.28]));
        }
        Beast::Sheep => {
            // [sc-nature] Icelandic sheep: withers 0.68 m (ewes) to 0.78 m
            // (rams) (NordGen, Icelandic sheep breeds); body, point of
            // shoulder to pin bone, 0.85-1.1 x the withers in sheep body
            // measurements (Washera ewes 57.7 cm at 69 cm withers, Taye et
            // al. 2010, LRRD 22(9)): back 0.72 m, body 0.8 m (the 1.15 m
            // body before cited a breed standard that gives no length).
            quadruped(&mut m, 0.8, 0.72, 0.48, [0.72, 0.7, 0.64], [0.12, 0.11, 0.1], 0.12);
        }
        Beast::Fox | Beast::ArcticFox | Beast::Coyote => {
            let (coat, legs) = match b {
                Beast::Fox => ([0.62, 0.26, 0.07], [0.15, 0.1, 0.08]),
                Beast::ArcticFox => ([0.78, 0.78, 0.76], [0.6, 0.6, 0.58]),
                _ => ([0.45, 0.38, 0.28], [0.35, 0.3, 0.22]),
            };
            // [sc-nature] Red fox shoulder 0.35-0.5 m, body 0.45-0.9 m;
            // coyote shoulder 0.58-0.66 m; arctic fox shoulder 0.25-0.3 m,
            // body 0.46-0.68 m (it was drawn the red fox's size).
            let s = match b {
                Beast::Coyote => 1.3,
                Beast::ArcticFox => 0.72,
                _ => 1.0,
            };
            quadruped(&mut m, 0.7 * s, 0.42 * s, 0.24 * s, coat, legs, 0.12 * s);
            // The brush.
            m.beam(Vec3::new(-0.33 * s, 0.33 * s, 0.0), Vec3::new(-0.75 * s, 0.22 * s, 0.0), 0.11 * s, c4(coat));
        }
        Beast::Rabbit | Beast::Hare => {
            let coat = if b == Beast::Hare { [0.62, 0.6, 0.56] } else { [0.4, 0.32, 0.24] };
            let s = if b == Beast::Hare { 1.3 } else { 1.0 };
            m.boxed(Vec3::new(0.0, 0.16 * s, 0.0), Vec3::new(0.34 * s, 0.22 * s, 0.2 * s), 0.0, c4(coat));
            m.boxed(Vec3::new(0.18 * s, 0.27 * s, 0.0), Vec3::new(0.14 * s, 0.13 * s, 0.12 * s), 0.0, c4(coat));
            for z in [-0.03f32, 0.03] {
                m.beam(Vec3::new(0.16 * s, 0.32 * s, z * s), Vec3::new(0.12 * s, 0.48 * s, z * 1.6 * s), 0.035 * s, c4(coat));
            }
            m.boxed(Vec3::new(-0.18 * s, 0.2 * s, 0.0), Vec3::splat(0.07 * s), 0.0, c4([0.8, 0.8, 0.78]));
        }
        Beast::Monkey => {
            let coat = [0.3, 0.2, 0.12];
            m.boxed(Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.32, 0.28, 0.22), 0.0, c4(coat));
            m.boxed(Vec3::new(0.18, 0.62, 0.0), Vec3::new(0.18, 0.18, 0.16), 0.0, c4([0.5, 0.38, 0.28]));
            for (x, z) in [(0.12, 0.08), (0.12, -0.08), (-0.12, 0.08), (-0.12, -0.08)] {
                m.beam(Vec3::new(x, 0.32, z), Vec3::new(x, 0.0, z), 0.05, c4(coat));
            }
            m.beam(Vec3::new(-0.15, 0.45, 0.0), Vec3::new(-0.45, 0.75, 0.0), 0.04, c4(coat));
            m.beam(Vec3::new(-0.45, 0.75, 0.0), Vec3::new(-0.35, 0.95, 0.0), 0.04, c4(coat));
        }
        Beast::Lizard => {
            let c = [0.25, 0.32, 0.12];
            m.boxed(Vec3::new(0.0, 0.05, 0.0), Vec3::new(0.32, 0.07, 0.1), 0.0, c4(c));
            m.boxed(Vec3::new(0.2, 0.06, 0.0), Vec3::new(0.1, 0.06, 0.07), 0.0, c4(c));
            m.beam(Vec3::new(-0.15, 0.04, 0.0), Vec3::new(-0.5, 0.02, 0.06), 0.04, c4(c));
            for (x, z) in [(0.1, 0.09), (0.1, -0.09), (-0.1, 0.09), (-0.1, -0.09)] {
                m.beam(Vec3::new(x, 0.04, 0.0), Vec3::new(x + 0.03, 0.0, z), 0.025, c4(c));
            }
        }
        Beast::Duck => {
            m.boxed(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.42, 0.16, 0.22), 0.0, c4([0.35, 0.28, 0.2]));
            m.boxed(Vec3::new(0.2, 0.24, 0.0), Vec3::new(0.12, 0.14, 0.11), 0.0, c4([0.06, 0.28, 0.12]));
            m.boxed(Vec3::new(0.3, 0.22, 0.0), Vec3::new(0.09, 0.03, 0.06), 0.0, c4([0.8, 0.6, 0.1]));
        }
        // [sc-nature] Wingspans: a starling or blackbird 0.34-0.42 m (was
        // 0.45), a scarlet macaw ~1 m (was 0.8), a raven 1.0-1.5 m, a
        // herring gull 1.25-1.55 m (RSPB / Cornell All About Birds).
        Beast::Songbird => bird(&mut m, 0.38, [0.3, 0.22, 0.15], [0.25, 0.2, 0.15]),
        Beast::Parrot => bird(&mut m, 1.0, [0.75, 0.08, 0.05], [0.1, 0.35, 0.75]),
        Beast::Raven => bird(&mut m, 1.0, [0.04, 0.04, 0.05], [0.05, 0.05, 0.06]),
        Beast::Gull => bird(&mut m, 1.3, [0.9, 0.9, 0.88], [0.6, 0.62, 0.66]),
    }
    m
}

// ── the system ──────────────────────────────────────────────────────────

#[derive(Component)]
pub(super) struct Critter {
    key: u64,
    k: usize,
}

struct Group {
    plan: GroupPlan,
    ents: Vec<Entity>,
}

#[derive(Default)]
pub(super) struct WildState {
    meshes: HashMap<Beast, Handle<Mesh>>,
    /// Triangles of each beast's mesh (for the render stats).
    tris: HashMap<Beast, usize>,
    mat: Option<Handle<StandardMaterial>>,
    anchor: Option<SVec2>,
    /// What the cached field and road bins were made for.
    made_for: Option<(u64, u64, usize, Flora)>,
    field: Option<ForestField>,
    ways: Option<NearWays>,
    groups: HashMap<u64, Group>,
    /// [r19-wild] The Nature detail the groups were planned at.
    detail: NatureDetail,
}

/// [r19-wild] At Nature detail Low, about this share of the planned groups
/// is kept (picked by the group's own hash, so the same ones stay).
const LOW_SHARE: f32 = 0.35;

/// Where the camera looks at the ground, and its height over it.
fn camera_ground(w: &World, cam: &GlobalTransform) -> (SVec2, f32) {
    let p = cam.translation();
    let fwd = cam.forward();
    let ground = w.surface_height(SVec2::new(p.x, p.z));
    let height = p.y - ground;
    // Halfway to where the view's centre meets the ground (capped).
    let reach = if fwd.y < -0.05 { (height / -fwd.y).min(500.0) } else { 300.0 };
    let at = Vec3::new(p.x, 0.0, p.z) + Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero() * (reach * fwd.xz().length()).min(500.0) * 0.6;
    (SVec2::new(at.x, at.z), height)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_wildlife(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    time: Res<Time>,
    mut stats: ResMut<RenderStats>,
    mut st: Local<WildState>,
    lighting: Res<Lighting>,
    camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    mut critters: Query<(&Critter, &mut Transform, &ViewVisibility)>,
) {
    let _t = crate::frame_stats::span("sync_wildlife");
    let w = &sim.world;
    let flora = assets.palette.flora;
    let cam = camera.iter().next().copied();
    let despawn_all = |commands: &mut Commands, st: &mut WildState| {
        for (_, g) in st.groups.drain() {
            for e in g.ents {
                commands.entity(e).despawn();
            }
        }
        st.anchor = None;
    };
    let Some(cam) = cam else { return };
    // [r19-wild] Nature detail: Off draws no animals; a change replans.
    let detail = lighting.nature;
    if detail != st.detail {
        st.detail = detail;
        despawn_all(&mut commands, &mut *st);
    }
    if detail == NatureDetail::Off {
        stats.wildlife = 0;
        stats.nature_drawn[2] = 0;
        stats.nature_drawn[3] = 0;
        return;
    }
    let (at, height) = camera_ground(w, &cam);
    if height > MAX_HEIGHT || sim.full_rebuild {
        despawn_all(&mut commands, &mut *st);
        stats.wildlife = 0;
        if height > MAX_HEIGHT {
            stats.nature_drawn[2] = 0;
            stats.nature_drawn[3] = 0;
            return;
        }
    }
    if st.mat.is_none() {
        st.mat = Some(materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, ..default() }));
        for b in Beast::ALL {
            let m = beast_mesh(b);
            st.tris.insert(b, m.indices.len() / 3);
            st.meshes.insert(b, meshes.add(shared_mesh(&m, false)));
        }
    }
    // The field and the road bins, remade when the roads, zones, seed or climate change.
    let made_for = (w.config.seed, w.roads.version, w.zones.len(), flora);
    if st.made_for != Some(made_for) {
        let half = w.config.half_extent * 2.0;
        st.field = Some(ForestField::new(w.config.seed, flora).with_preserves(preserve_outlines(w)).with_cover(w.landscape.site_cover_fn(), nd_procgen::terrain::forest::MAX_TREES));
        st.ways = Some(NearWays::new(&w.roads, SHY, half, |_| true));
        st.made_for = Some(made_for);
        despawn_all(&mut commands, &mut *st);
    }
    if st.anchor.is_none_or(|a| a.distance(at) > REPLAN) {
        st.anchor = Some(at);
        let (field, ways) = (st.field.as_ref().unwrap(), st.ways.as_ref().unwrap());
        let flat = w.landscape.is_flat();
        let lots: Vec<(SVec2, SVec2, nd_sim::LotId, &nd_sim::zoning::Lot)> = w
            .lots
            .iter()
            .filter(|(_, l)| l.polygon.len() >= 3 && l.center.distance(at) < REACH + 300.0)
            .map(|(id, l)| {
                let lo = l.polygon.iter().copied().fold(SVec2::splat(f32::MAX), SVec2::min);
                let hi = l.polygon.iter().copied().fold(SVec2::splat(f32::MIN), SVec2::max);
                (lo, hi, id, l)
            })
            .collect();
        let zones: Vec<&[SVec2]> = w.zones.values().filter(|z| z.polygon.len() >= 3).map(|z| z.polygon.as_slice()).collect();
        let spot = |p: SVec2| {
            let water = if flat { 1e4 } else { w.landscape.water_distance(p) };
            let lot = lots.iter().find(|(lo, hi, _, l)| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y && nd_sim::geom::point_in_polygon(p, &l.polygon));
            let preserve = lot.is_some_and(|(_, _, id, l)| is_preserve(w, *id, l));
            let park = lot.is_some_and(|(_, _, _, l)| is_park(l));
            let zoned = lot.is_some() || zones.iter().any(|z| nd_sim::zoning::point_in_polygon(p, z));
            let quiet = !ways.near(p);
            let small_ok = !near_road(ways, p, SHY * 0.5);
            let wild = (preserve || park || !zoned) && small_ok && water > 4.0;
            let site = Site { height: 0.0, water, slope: 0.0, relief: 0.0 };
            let density = if wild { field.density(p, &site) } else { 0.0 };
            Spot { density, water, wild: wild || water < -10.0 && !zoned, preserve, park, quiet: quiet || preserve }
        };
        let mut plans = plan_groups(at, w.config.seed, flora, &spot);
        if detail == NatureDetail::Low {
            plans.retain(|p| h01(p.key, 77) < LOW_SHARE);
        }
        let keep: std::collections::HashSet<u64> = plans.iter().map(|p| p.key).collect();
        let gone: Vec<u64> = st.groups.keys().copied().filter(|k| !keep.contains(k)).collect();
        for k in gone {
            if let Some(g) = st.groups.remove(&k) {
                for e in g.ents {
                    commands.entity(e).despawn();
                }
            }
        }
        let mat = st.mat.clone().unwrap();
        for p in plans {
            if st.groups.contains_key(&p.key) {
                continue;
            }
            let mesh = st.meshes[&p.beast].clone();
            let y = w.surface_height(p.home);
            let range = VisibilityRange { start_margin: 0.0..0.0, end_margin: 260.0..320.0, use_aabb: false };
            let ents = (0..p.n).map(|k| commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(p.home.x, y, p.home.y), NotShadowReceiver, range.clone(), Critter { key: p.key, k })).id()).collect();
            st.groups.insert(p.key, Group { plan: p, ents });
        }
        stats.wildlife = st.groups.values().map(|g| g.ents.len()).sum();
    }
    let t = time.elapsed_secs();
    let (mut items, mut tris) = (0, 0);
    for (c, mut tf, seen) in critters.iter_mut() {
        let Some(g) = st.groups.get(&c.key) else { continue };
        if seen.get() {
            items += 1;
            tris += st.tris.get(&g.plan.beast).copied().unwrap_or(0);
        }
        let (pos, rot) = pose(w, &g.plan, c.k, t);
        tf.translation = pos;
        tf.rotation = rot;
    }
    stats.nature_drawn[2] = items;
    stats.nature_drawn[3] = tris;
}

fn near_road(ways: &NearWays, p: SVec2, reach: f32) -> bool {
    let (c, r) = ways.cell_of(p);
    if c < 0 || r < 0 || c >= ways.cols || r >= ways.rows {
        return false;
    }
    ways.bins[(r * ways.cols + c) as usize].iter().any(|&(a, b)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < reach)
}

fn smoothstep(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where member `k` of a group is at time `t`, and which way it faces.
fn pose(w: &World, g: &GroupPlan, k: usize, t: f32) -> (Vec3, Quat) {
    let seed = g.key ^ (k as u64).wrapping_mul(0x9E37_79B9);
    let r = |s: u64| h01(seed, s);
    if g.beast.flies() {
        // A flock wheeling over its home, drifting round it.
        let base = h01(g.key, 40) * std::f32::consts::TAU;
        let drift = SVec2::new((t * 0.03 + base).cos(), (t * 0.023 + base).sin()) * 30.0;
        let centre = g.home + drift;
        let rr = 6.0 + 16.0 * r(1);
        let sp = 0.35 + 0.3 * r(2);
        let dir = if h01(g.key, 41) < 0.5 { 1.0 } else { -1.0 };
        let a = r(3) * std::f32::consts::TAU + dir * sp * t;
        let ground = w.surface_height(centre);
        let hh = if g.beast == Beast::Gull { 10.0 } else { 14.0 } + 12.0 * r(4) + (t * 0.6 + a).sin() * 1.5;
        let p = Vec3::new(centre.x + a.cos() * rr, ground + hh, centre.y + a.sin() * rr);
        let heading = -a - dir * std::f32::consts::FRAC_PI_2;
        let flap = (t * (7.0 + 4.0 * r(5)) + a).sin() * 0.4;
        return (p, Quat::from_rotation_y(heading) * Quat::from_rotation_x(dir * 0.3 + flap));
    }
    let (radius, leg, moving) = g.beast.gait();
    // Each member keeps its place in the group round the leader's path.
    let off = if k == 0 { SVec2::ZERO } else { SVec2::from_angle(r(1) * std::f32::consts::TAU) * (1.5 + 3.5 * r(2)) * if g.beast.small() { 0.6 } else { 1.0 } };
    let phase = h01(g.key, 50) * 10.0 + r(6) * 0.15;
    let s = t / leg + phase;
    let seg = s.floor();
    let f = s - seg;
    let way = |n: f32| {
        let q = n as i64 as u64;
        let a = h01(g.key ^ q.wrapping_mul(0xA5A5), 60) * std::f32::consts::TAU;
        g.home + SVec2::from_angle(a) * radius * h01(g.key ^ q.wrapping_mul(0x5A5A), 61).sqrt()
    };
    let (a, b) = (way(seg), way(seg + 1.0));
    // A little lag per member so a herd strings out.
    let m = smoothstep((f - 0.06 * r(7)) / moving);
    let p2 = a + (b - a) * m + off;
    let dir = (b - a).normalize_or(SVec2::X);
    let mut y = w.surface_height(p2);
    let in_motion = m > 0.0 && m < 1.0;
    if g.beast.swims() {
        y += 0.02 + (t * 1.3 + r(8) * 6.0).sin() * 0.03;
    } else if matches!(g.beast, Beast::Rabbit | Beast::Hare) && in_motion {
        y += (f * 40.0).sin().abs() * 0.18;
    }
    // Grazing: the head down while standing (a tilt forward).
    let graze = if !in_motion && !g.beast.swims() && (t * 0.3 + r(9) * 9.0).sin() > 0.2 { -0.18 } else { 0.0 };
    let rot = Quat::from_rotation_y(-dir.y.atan2(dir.x)) * Quat::from_rotation_z(graze);
    (Vec3::new(p2.x, y, p2.y), rot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(_: SVec2) -> Spot {
        Spot { density: 0.8, water: 1e4, wild: true, preserve: false, park: false, quiet: true }
    }

    #[test]
    fn groups_and_animals_are_capped() {
        let all_preserve = |_: SVec2| Spot { preserve: true, ..open(SVec2::ZERO) };
        for f in [Flora::Leafy, Flora::Palms, Flora::Dry, Flora::Conifers, Flora::Moss] {
            let plans = plan_groups(SVec2::new(100.0, -50.0), 3, f, &all_preserve);
            assert!(plans.len() <= MAX_GROUPS);
            assert!(plans.iter().map(|p| p.n).sum::<usize>() <= MAX_ANIMALS);
            assert!(!plans.is_empty());
        }
    }

    #[test]
    fn none_in_the_city_and_most_in_preserves() {
        let city = |_: SVec2| Spot { density: 0.0, water: 1e4, wild: false, preserve: false, park: false, quiet: false };
        assert!(plan_groups(SVec2::ZERO, 1, Flora::Leafy, &city).is_empty());
        let meadow = |_: SVec2| Spot { density: 0.05, ..open(SVec2::ZERO) };
        let preserve = |_: SVec2| Spot { preserve: true, ..open(SVec2::ZERO) };
        let a = plan_groups(SVec2::ZERO, 1, Flora::Leafy, &meadow).len();
        let b = plan_groups(SVec2::ZERO, 1, Flora::Leafy, &open).len();
        let c = plan_groups(SVec2::ZERO, 1, Flora::Leafy, &preserve).len();
        assert!(a < b && b < c, "meadow {a} < forest {b} < preserve {c}");
    }

    #[test]
    fn the_animals_follow_the_climate() {
        let kinds = |f: Flora| (0..50).map(|k| beast_for(f, Cover::Forest, false, false, k as f32 / 50.0)).collect::<Vec<_>>();
        assert!(kinds(Flora::Leafy).contains(&Beast::Deer));
        assert!(kinds(Flora::Palms).contains(&Beast::Monkey));
        assert!(kinds(Flora::Dry).contains(&Beast::Camel));
        assert!(kinds(Flora::Conifers).contains(&Beast::Elk));
        assert!(!kinds(Flora::Dry).contains(&Beast::Deer));
        assert_eq!(beast_for(Flora::Dry, Cover::Open, true, false, 0.5), Beast::Duck);
        for b in Beast::ALL {
            assert!(!beast_mesh(b).positions.is_empty());
        }
    }
}
