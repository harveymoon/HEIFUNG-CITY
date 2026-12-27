//! [r25-walled] Street kits: how a district story dresses its streets.
//!
//! **The one place** that says, per story, how its streets look: the ground
//! (asphalt and paving tint, wear, puddles), kerbs and markings, the street
//! lamp (model, colour, brightness, spacing, dead and flickering shares),
//! overhead wires (none, a few festoons, or dense tangles of cables,
//! service drops, transformers and junction boxes), street clutter and a
//! gate over the street where it enters the district.
//!
//! - A story without a kit (and a district with no story) is drawn exactly
//!   as before: [`kit_for`] gives `None` and every pass takes its old path.
//! - **Which kit a street takes.** A run of street (junction to junction)
//!   samples the district on both its sides every 8 m (just inside the lots);
//!   the kit story with the most samples wins if it holds at least half of
//!   them, so a street inside a district takes its kit, a street on the
//!   border takes the district's side (half the samples) all along, and a
//!   street that only grazes a corner keeps the plain look. Ties between two
//!   kits go to the story first in [`Story::ALL`]. Deterministic, read from
//!   the district grid only; the sim does not know about kits.
//! - **Junctions** take the kit most of their arms have (ties as above), so
//!   a pad matches the streets that meet at it.
//! - **Frame cost.** Lamps and gates go into the street mesh (one batch per
//!   surface, as every lamp did). Wires, poles and clutter go into
//!   [`StreetDressing`] cells: one merged mesh per run per surface in the
//!   shared distance bands (`Lod::Mid` for poles and wires, 700 m; `Lod::Near`
//!   for clutter, 320 m), so they cost nothing zoomed out.
//! - **Phase 3** (todo "District stories change the streets too") adds the
//!   other stories' kits as more `StreetKit` values here and the gameplay
//!   rules (speed limits, bike lanes, crossings, fear) beside them in the
//!   sim: see DESIGN.md "District stories: street kits".

use super::*;
use crate::mesh::MeshData;
use crate::surface::Lod;
use nd_sim::districts::Districts;
use nd_sim::hash::{mix, unit};
use nd_sim::stories::Story;

// [r25-stories] The kits' data (lamps, wires, clutter, gates, colours) is
// the story table's `street_kit` (`nd_sim::story_defs`); this file draws it.
pub use nd_sim::story_defs::{Clutter, Gate, LampKit, LampModel, StreetKit, Wires, AMBER, FLUORESCENT, SODIUM};

/// The street kit of a story, or `None`: the plain street (every story
/// without a kit yet, and no story). From the story table.
pub fn kit_for(story: Story) -> Option<&'static StreetKit> {
    story.def().street_kit.as_ref()
}

/// The story of each run's kit (`None`: the plain street): see the module
/// docs for the rule.
pub(super) fn run_stories(roads: &RoadNetwork, runs: &[Run], districts: &Districts) -> Vec<Option<Story>> {
    runs.iter()
        .map(|run| {
            if run.kind != RoadKind::Street {
                return None;
            }
            let seg = roads.segment(run.first);
            if seg.is_motorway() || seg.tunnel {
                return None;
            }
            let reach = seg.half_width() + SIDEWALK + 4.0;
            let line = Polyline::new(&run.points);
            let len = path_length(&run.points);
            let mut counts = [0u32; 12];
            let mut total = 0u32;
            let mut s = 2.0f32.min(len * 0.5);
            while s <= len {
                let (p, d) = line.at(s);
                let right = Vec2::new(-d.y, d.x);
                for side in [-1.0f32, 1.0] {
                    total += 1;
                    // [r25-stories] the city story's kit outside the districts
                    if let Some(st) = districts.story_at(p + right * side * reach).and_then(|x| x.story).filter(|st| kit_for(*st).is_some()) {
                        counts[Story::ALL.iter().position(|x| *x == st).unwrap_or(0)] += 1;
                    }
                }
                s += 8.0;
            }
            best_story(&counts, total)
        })
        .collect()
}

/// The kit story with the most votes if it holds at least half of `total`
/// (ties to the first in `Story::ALL`).
fn best_story(counts: &[u32; 12], total: u32) -> Option<Story> {
    let (k, n) = counts.iter().enumerate().fold((0usize, 0u32), |b, (k, n)| if *n > b.1 { (k, *n) } else { b });
    (n > 0 && n * 2 >= total).then_some(Story::ALL[k])
}

/// The kit story of each junction: the one most of its arms' runs have
/// (half or more of them).
pub(super) fn node_stories(roads: &RoadNetwork, arm_run: &HashMap<(u32, u32), usize>, run_story: &[Option<Story>]) -> HashMap<u32, Story> {
    let mut out = HashMap::new();
    if run_story.iter().all(Option::is_none) {
        return out;
    }
    for (i, node) in roads.nodes.iter().enumerate() {
        let mut counts = [0u32; 12];
        let mut total = 0;
        for s in node.segments.iter().filter(|s| roads.segment(**s).alive && roads.segment(**s).is_street()) {
            if let Some(&ri) = arm_run.get(&(i as u32, s.0)) {
                total += 1;
                if let Some(st) = run_story[ri] {
                    counts[Story::ALL.iter().position(|x| *x == st).unwrap_or(0)] += 1;
                }
            }
        }
        if let Some(st) = best_story(&counts, total) {
            out.insert(i as u32, st);
        }
    }
    out
}

/// A lamp's light as the renderer shows it: colour, brightness against a
/// plain lamp, and whether it flickers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampTone {
    pub rgb: [f32; 3],
    pub k: f32,
    pub flicker: bool,
}

/// Key of a lamp head in [`StreetDressing::lamp_tones`]: its place on the
/// ground to a decimetre (the head may be lifted onto a profile after).
pub fn lamp_key(p: Vec3) -> (i32, i32) {
    ((p.x * 10.0).round() as i32, (p.z * 10.0).round() as i32)
}

/// What the kits draw beside the street mesh.
#[derive(Default)]
pub struct StreetDressing {
    /// Per run with a kit: its poles and wires (`Lod::Mid`) and clutter
    /// (`Lod::Near`), any glow in the base layer.
    pub cells: Vec<Geometry>,
    /// Puddles: flat dark shapes for a glossy material.
    pub puddles: MeshData,
    /// The kit lamps' lights by [`lamp_key`]; a lamp not here is a plain one.
    pub lamp_tones: HashMap<(i32, i32), LampTone>,
    /// [r25-stories] Where steam rises from the street (the top of each
    /// steam stack over a manhole): the renderer puffs it.
    pub steam: Vec<Vec3>,
}

impl StreetDressing {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.puddles.is_empty() && self.lamp_tones.is_empty() && self.steam.is_empty()
    }
}

fn tint(c: [f32; 3], k: [f32; 3]) -> [f32; 3] {
    [c[0] * k[0], c[1] * k[1], c[2] * k[2]]
}

/// A kit's ground colours over a palette.
pub trait KitColours {
    fn asphalt_c(&self, pal: &Palette) -> [f32; 4];
    fn paving_c(&self, pal: &Palette) -> [f32; 4];
    fn kerb_c(&self, pal: &Palette) -> [f32; 4];
}

impl KitColours for StreetKit {
    fn asphalt_c(&self, pal: &Palette) -> [f32; 4] {
        rgba(tint(pal.asphalt, self.asphalt))
    }
    fn paving_c(&self, pal: &Palette) -> [f32; 4] {
        rgba(tint(pal.paving, self.paving))
    }
    fn kerb_c(&self, pal: &Palette) -> [f32; 4] {
        rgba(tint(pal.curb, self.kerb))
    }
}

/// A unit hash of a place and a salt.
fn h01(p: Vec2, salt: u64) -> f32 {
    unit(mix(mix(p.x.to_bits() as u64, p.y.to_bits() as u64), salt))
}

// ── lamps ───────────────────────────────────────────────────────────────────

/// The kit's lamps along a run's pavements (in place of the plain ones):
/// returns where they stand (arc length, side) for the furniture after.
#[allow(clippy::too_many_arguments)]
pub(super) fn kit_lamps(kit: &StreetKit, g: &mut Geometry, dress: &mut StreetDressing, len: f32, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool, hw: f32) -> Vec<(f32, f32)> {
    let lk = &kit.lamp;
    let mut out = Vec::new();
    let mut s = 6.0;
    let mut side = 1.0f32;
    while s < len - 4.0 {
        let sides: &[f32] = if lk.paired { &[-1.0, 1.0] } else { std::slice::from_ref(&side) };
        for &sd in sides {
            let (p, d, right) = at(s, sd, hw + 0.7);
            if !ok(p, s, sd) {
                continue;
            }
            let pick = h01(p, 0x1A3F);
            let total: f32 = lk.models.iter().map(|m| m.1).sum();
            let mut acc = 0.0;
            let mut mi = 0;
            for (k, (_, w)) in lk.models.iter().enumerate() {
                acc += w / total;
                if pick <= acc {
                    mi = k;
                    break;
                }
                mi = k;
            }
            let model = lk.models[mi].0;
            let rgb = lk.rgb[mi.min(lk.rgb.len() - 1)];
            let dead = h01(p, 0xDEAD) < lk.dead;
            let flicker = !dead && h01(p, 0xF11C) < lk.flicker;
            let toward = -right * sd;
            let head = draw_lamp(g, model, p, toward, d, rgb, !dead, lk.brightness);
            if !dead {
                g.lamps.push(head);
                dress.lamp_tones.insert(lamp_key(head), LampTone { rgb, k: lk.brightness, flicker });
            }
            out.push((s, sd));
        }
        let gap = lk.spacing.0 + (lk.spacing.1 - lk.spacing.0) * unit(mix(s.to_bits() as u64, len.to_bits() as u64 ^ 0x5AC3));
        s += gap;
        side = -side;
    }
    out
}

/// One kit lamp at `p` (on the pavement), its head reaching `toward` the
/// road; `lit` false draws a dead lantern. Returns the head (the light).
#[allow(clippy::too_many_arguments)]
fn draw_lamp(g: &mut Geometry, model: LampModel, p: Vec2, toward: Vec2, along: Vec2, rgb: [f32; 3], lit: bool, k: f32) -> Vec3 {
    let t3 = Vec3::new(toward.x, 0.0, toward.y);
    let glow = |c: [f32; 3]| rgba(mul(c, if lit { 1.6 * k.max(0.5) } else { 0.0 }));
    let dead = rgba([0.06, 0.06, 0.055]);
    match model {
        LampModel::Cobra => {
            let h = 7.5;
            let conc = rgba([0.32, 0.31, 0.3]);
            g.part(Concrete).cylinder(p, 0.16, 0.1, 0.0, h, 6, conc);
            let base = Vec3::new(p.x, h - 0.3, p.y);
            let tip = base + t3 * 1.6 + Vec3::Y * 0.25;
            g.part(Matte).beam(base, tip, 0.08, rgba(CHARCOAL));
            let yaw = toward.y.atan2(toward.x);
            g.part(Matte).boxed(tip + t3 * 0.3, Vec3::new(0.75, 0.16, 0.3), yaw, rgba(CHARCOAL));
            let lens = tip + t3 * 0.3 - Vec3::Y * 0.09;
            if lit {
                g.part(Glow).boxed(lens, Vec3::new(0.55, 0.04, 0.22), yaw, glow(rgb));
            } else {
                g.part(Matte).boxed(lens, Vec3::new(0.55, 0.04, 0.22), yaw, dead);
            }
            lens - Vec3::Y * 0.15
        }
        LampModel::Tube => {
            let h = 5.2;
            let steel = rgba([0.2, 0.21, 0.2]);
            g.part(Metal).cylinder(p, 0.07, 0.06, 0.0, h, 6, steel);
            let top = Vec3::new(p.x, h, p.y);
            let end = top + t3 * 0.9;
            g.part(Metal).beam(top - Vec3::Y * 0.1, end, 0.06, steel);
            // A bare tube across the bracket's end, its cage a dark slat.
            let a3 = Vec3::new(along.x, 0.0, along.y);
            let c = end - Vec3::Y * 0.12;
            g.part(Matte).beam(c - a3 * 0.65 + Vec3::Y * 0.06, c + a3 * 0.65 + Vec3::Y * 0.06, 0.1, rgba(DARK));
            if lit {
                g.part(Glow).tube(c - a3 * 0.6, c + a3 * 0.6, 0.035, 5, glow(rgb));
            } else {
                g.part(Matte).tube(c - a3 * 0.6, c + a3 * 0.6, 0.035, 5, dead);
            }
            // A box and a loose cable down the pole.
            g.part(Metal).boxed(Vec3::new(p.x, 2.6, p.y) + t3 * -0.12, Vec3::new(0.3, 0.42, 0.18), toward.y.atan2(toward.x), rgba([0.24, 0.26, 0.22]));
            c - Vec3::Y * 0.15
        }
        LampModel::Lanterns => {
            let h = 5.4;
            let black = rgba([0.04, 0.035, 0.04]);
            g.part(Matte).cylinder(p, 0.11, 0.08, 0.0, h, 8, black);
            g.part(Matte).cylinder(p, 0.2, 0.16, 0.0, 0.5, 8, black);
            let a3 = Vec3::new(along.x, 0.0, along.y);
            let bar = Vec3::new(p.x, h - 0.4, p.y);
            g.part(Matte).beam(bar - a3 * 0.6, bar + a3 * 0.6, 0.07, black);
            for s in [-0.55f32, 0.55] {
                let c = bar + a3 * s - Vec3::Y * 0.32;
                g.part(Matte).beam(bar + a3 * s, c + Vec3::Y * 0.2, 0.03, black);
                let cc = Vec2::new(c.x, c.z);
                g.part(Glow).cylinder_capped(cc, 0.17, 0.17, c.y - 0.2, c.y + 0.2, 8, true, true, glow(rgb));
            }
            // A banner down the post, readable by day.
            let banner = [rgba([0.75, 0.08, 0.22]), rgba([0.85, 0.45, 0.05]), rgba([0.6, 0.06, 0.5])][(h01(p, 0xBA77) * 3.0).min(2.0) as usize];
            let mid = Vec3::new(p.x, h - 1.9, p.y) + t3 * 0.32;
            g.part(Panel).boxed(mid, Vec3::new(0.04, 1.6, 0.5), toward.y.atan2(toward.x), banner);
            g.part(Glow).decal(mid + Vec3::Y * 0.55 + a3 * 0.03, t3, Vec3::Y, 0.4, 0.05, a3, rgba(mul(AMBER, 0.8)));
            g.part(Glow).decal(mid + Vec3::Y * 0.55 - a3 * 0.03, t3, Vec3::Y, 0.4, 0.05, -a3, rgba(mul(AMBER, 0.8)));
            Vec3::new(p.x, h - 0.6, p.y)
        }
    }
}

// ── wires ───────────────────────────────────────────────────────────────────

/// A cable colour: near-black, some grey or faded.
fn cable_c(h: f32) -> [f32; 4] {
    if h < 0.6 {
        rgba([0.025, 0.025, 0.028])
    } else if h < 0.85 {
        rgba([0.07, 0.07, 0.065])
    } else {
        rgba([0.14, 0.12, 0.08])
    }
}

/// The Walled Quarter's tangle on one run: concrete and wooden poles at the
/// kerb on both sides (14-20 m), cables along each side between them,
/// across the street to the far poles (6-12 m up, sagging), service drops
/// to the facades, transformers and junction boxes. Real-world scale
/// (docs/scale): poles 8-11 m, wires 6-12 m up.
pub(super) fn wire_tangle(g: &mut Geometry, len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    let pole_off = hw + 0.45;
    let facade = hw + SIDEWALK + 0.35;
    let mut poles: [Vec<(f32, Vec3)>; 2] = [Vec::new(), Vec::new()];
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let mut s = 3.0 + 7.0 * k as f32;
        while s < len - 2.0 {
            let (p, d, right) = at(s, side, pole_off);
            let hh = unit(mix(seed, s.to_bits() as u64 ^ (k as u64) << 40));
            if ok(p, s, side) {
                let h = 8.0 + 3.0 * hh;
                let wood = hh < 0.4;
                if wood {
                    g.part(Wood).cylinder(p, 0.14, 0.09, 0.0, h, 6, rgba([0.16, 0.12, 0.09]));
                } else {
                    g.part(Concrete).cylinder(p, 0.17, 0.11, 0.0, h, 6, rgba([0.3, 0.3, 0.29]));
                }
                let r3 = Vec3::new(right.x, 0.0, right.y);
                let yaw = d.y.atan2(d.x);
                for (ch, w) in [(h - 0.4, 1.9f32), (h - 1.3, 1.3)] {
                    g.part(Wood).boxed(Vec3::new(p.x, ch, p.y), Vec3::new(0.1, 0.1, w), yaw, rgba([0.14, 0.11, 0.09]));
                }
                // A transformer can on every third pole or so; boxes lower down.
                if hh > 0.62 {
                    let c = Vec2::new(p.x, p.y) - right * side * 0.38;
                    g.part(Metal).cylinder_capped(c, 0.32, 0.32, h - 3.6, h - 2.4, 8, true, true, rgba([0.33, 0.35, 0.33]));
                    g.part(Metal).cylinder_capped(c + right * side * 0.4, 0.22, 0.22, h - 3.3, h - 2.6, 8, true, true, rgba([0.3, 0.32, 0.3]));
                }
                if hh < 0.75 {
                    g.part(Metal).boxed(Vec3::new(p.x, 3.0 + hh, p.y) + r3 * side * 0.25, Vec3::new(0.45, 0.65, 0.28), yaw, rgba([0.22 + hh * 0.1, 0.24, 0.21]));
                }
                poles[k].push((s, Vec3::new(p.x, h, p.y)));
                // Service drops to the facade behind: two or three, fanned.
                let n = 2 + (hh * 2.0) as usize;
                for j in 0..n {
                    let ds = (j as f32 - (n as f32 - 1.0) * 0.5) * 3.2 + hh * 1.5;
                    let (q, _, _) = at((s + ds).clamp(0.0, len), side, facade);
                    let y = 4.2 + 3.0 * unit(mix(seed ^ 0xD20, (s.to_bits() as u64) << 8 | j as u64));
                    let end = Vec3::new(q.x, y, q.y);
                    g.part(Matte).wire(Vec3::new(p.x, h - 1.3 - 0.25 * j as f32, p.y), end, 0.5, 0.06, cable_c(unit(mix(seed, j as u64 ^ 0xC0))));
                    g.part(Metal).boxed(end, Vec3::new(0.22, 0.3, 0.22), yaw, rgba([0.2, 0.2, 0.19]));
                    // Down the wall from the box, a cable to near the ground.
                    if j == 0 {
                        g.part(Matte).beam(end, Vec3::new(q.x, 2.4, q.y), 0.07, cable_c(0.2));
                    }
                }
            }
            s += 14.0 + 6.0 * unit(mix(seed ^ 0x5717, s.to_bits() as u64 ^ k as u64));
        }
    }
    // Along each side, pole to pole: a bundle of cables at the crossarms.
    for side in &poles {
        for w in side.windows(2) {
            let (a, b) = (w[0].1, w[1].1);
            let span = a.distance(b);
            if span > 30.0 {
                continue;
            }
            for j in 0..4 {
                let dy = 0.35 + 0.35 * j as f32;
                let sag = 0.35 + 0.9 * unit(mix(seed ^ 0xA10, (w[0].0.to_bits() as u64) << 4 | j));
                g.part(Matte).wire(a - Vec3::Y * dy, b - Vec3::Y * dy, sag, if j == 2 { 0.14 } else { 0.065 }, cable_c(unit(mix(seed, j ^ 0xA))));
            }
        }
    }
    // Facade to facade across the street every 4-8 m, 6-12 m up: the
    // loose cables strung by hand between the blocks.
    let mut s = 2.0;
    while s < len - 2.0 {
        let hh = unit(mix(seed ^ 0xFAC, s.to_bits() as u64));
        let (a, _, _) = at(s, -1.0, facade);
        let (b, _, _) = at((s + (hh - 0.5) * 6.0).clamp(0.0, len), 1.0, facade);
        if ok(a, s, -1.0) && ok(b, s, 1.0) {
            for j in 0..1 + (hh * 3.0) as u32 {
                let ya = 6.0 + 6.0 * unit(mix(seed ^ 0xFA1, (s.to_bits() as u64) << 3 | j as u64));
                let yb = 6.0 + 6.0 * unit(mix(seed ^ 0xFA2, (s.to_bits() as u64) << 3 | j as u64));
                let sag = (0.4 + 1.6 * hh).min(ya.min(yb) - 6.0 + 0.6).max(0.2);
                g.part(Matte).wire(Vec3::new(a.x, ya, a.y), Vec3::new(b.x, yb, b.y), sag, 0.06, cable_c(unit(mix(seed, j as u64 ^ 0xF))));
            }
        }
        s += 4.0 + 4.0 * hh;
    }
    // Across the street: each pole to the nearest far poles, and some on
    // to the next (the tangle).
    for a in &poles[0] {
        let mut far: Vec<&(f32, Vec3)> = poles[1].iter().filter(|b| (b.0 - a.0).abs() < 26.0).collect();
        far.sort_by(|x, y| (x.0 - a.0).abs().total_cmp(&(y.0 - a.0).abs()));
        for (k, b) in far.iter().take(2).enumerate() {
            let n = if k == 0 { 3 } else { 1 };
            for j in 0..n {
                let dy = 0.6 + 0.45 * j as f32;
                let sag = 0.8 + 1.4 * unit(mix(seed ^ 0xC20, (a.0.to_bits() as u64) << 6 | (k as u64) << 3 | j as u64));
                let a3 = a.1 - Vec3::Y * dy;
                let b3 = b.1 - Vec3::Y * (dy + 0.3 * k as f32);
                // Keep the lowest sag 6 m clear of the road.
                let low = a3.y.min(b3.y) - sag;
                let sag = if low < 6.0 { (sag - (6.0 - low)).max(0.2) } else { sag };
                g.part(Matte).wire(a3, b3, sag, if j == 0 { 0.12 } else { 0.06 }, cable_c(unit(mix(seed, (j as u64) ^ 0xB))));
            }
        }
    }
}

/// Afterglow Mile's festoons: strings of warm bulbs and a banner across
/// the strip every 12-16 m, 6.5-8 m up, between the lamp line's posts.
pub(super) fn festoons(g: &mut Geometry, len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    let off = hw + SIDEWALK + 0.25;
    let mut s = 8.0;
    while s < len - 6.0 {
        let (a, d, _) = at(s, -1.0, off);
        let (b, _, _) = at(s + 2.0, 1.0, off);
        if ok(a, s, -1.0) && ok(b, s + 2.0, 1.0) {
            let hh = unit(mix(seed, s.to_bits() as u64));
            let (ya, yb) = (6.8 + hh * 1.2, 7.4 - hh * 0.8);
            let (a3, b3) = (Vec3::new(a.x, ya, a.y), Vec3::new(b.x, yb, b.y));
            let sag = 0.9 + hh * 0.5;
            g.part(Matte).wire(a3, b3, sag, 0.04, rgba([0.04, 0.04, 0.04]));
            let n = ((a3.distance(b3) / 0.9) as usize).max(4);
            for i in 1..n {
                let t = i as f32 / n as f32;
                let q = a3.lerp(b3, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t) + 0.1);
                let c = [AMBER, [1.0, 0.25, 0.3], [0.95, 0.3, 0.75]][(i + (hh * 3.0) as usize) % 3];
                g.part(Glow).cylinder_capped(Vec2::new(q.x, q.z), 0.11, 0.11, q.y - 0.11, q.y + 0.11, 4, true, true, rgba(mul(c, 1.5)));
            }
            // Every other one carries a banner, by day a strip of colour.
            if hh > 0.5 {
                let mid = a3.lerp(b3, 0.5) - Vec3::Y * (sag + 0.9);
                let across = (b3 - a3).normalize_or_zero();
                let face = Vec3::new(d.x, 0.0, d.y);
                let col = [rgba([0.8, 0.1, 0.2]), rgba([0.9, 0.5, 0.06]), rgba([0.65, 0.06, 0.55])][(hh * 6.0) as usize % 3];
                g.part(Tarp).decal(mid, across, Vec3::Y, 3.2, 0.9, face, col);
                g.part(Tarp).decal(mid, across, Vec3::Y, 3.2, 0.9, -face, col);
            }
        }
        s += 12.0 + 4.0 * unit(mix(seed ^ 0xFE57, s.to_bits() as u64));
    }
}

// ── clutter ─────────────────────────────────────────────────────────────────

/// The Walled Quarter's alley clutter along the walls (pavement's back):
/// rubbish bags, crates, stacked stools, gas bottles, hand carts, and a
/// water pipe at the foot of the wall.
pub(super) fn alley_clutter(g: &mut Geometry, walk: &[Vec2], len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    let back = hw + SIDEWALK - 0.45;
    for side in [-1.0f32, 1.0] {
        wall_pipe(g, walk, hw, side, ok);
        let mut s = 2.0 + 3.0 * unit(mix(seed, side.to_bits() as u64));
        while s < len - 1.5 {
            let (p, d, right) = at(s, side, back);
            let hh = unit(mix(seed ^ 0xC1u64, (s.to_bits() as u64) ^ side.to_bits() as u64));
            if ok(p, s, side) {
                let yaw = d.y.atan2(d.x);
                let r3 = Vec3::new(right.x, 0.0, right.y) * side;
                match (hh * 6.0) as u32 {
                    0 | 1 => {
                        // Rubbish bags in a heap.
                        for k in 0..4 {
                            let o = Vec2::new((k as f32 * 1.7).sin(), (k as f32 * 2.3).cos()) * 0.35;
                            let c = p + o;
                            g.part(Tarp).cylinder_capped(c, 0.3, 0.18, 0.0, 0.55 - k as f32 * 0.06, 6, false, true, rgba([0.03, 0.03, 0.035]));
                        }
                    }
                    2 => {
                        // Crates stacked.
                        for k in 0..3 {
                            let col = [rgba([0.6, 0.12, 0.08]), rgba([0.1, 0.3, 0.55]), rgba([0.7, 0.55, 0.1])][k % 3];
                            g.part(Matte).boxed(Vec3::new(p.x, 0.17 + 0.34 * k as f32, p.y), Vec3::new(0.55, 0.32, 0.4), yaw + 0.1 * k as f32, col);
                        }
                    }
                    3 => {
                        // Stacked plastic stools and gas bottles.
                        for k in 0..6 {
                            g.part(Matte).cylinder(p, 0.2, 0.16, 0.08 * k as f32, 0.08 * k as f32 + 0.06, 6, rgba([0.75, 0.1, 0.1]));
                        }
                        let b = p + Vec2::new(d.x, d.y) * 0.6;
                        g.part(Metal).cylinder_capped(b, 0.15, 0.15, 0.0, 0.8, 8, false, true, rgba([0.15, 0.3, 0.6]));
                    }
                    4 => {
                        // A hand cart, its handles up.
                        let c = Vec3::new(p.x, 0.55, p.y);
                        g.part(Wood).boxed(c, Vec3::new(1.4, 0.1, 0.8), yaw, rgba([0.3, 0.22, 0.14]));
                        g.part(Matte).beam(c + Vec3::new(d.x, 0.0, d.y) * 0.7, c + Vec3::new(d.x, 0.0, d.y) * 1.4 + Vec3::Y * 0.35, 0.05, rgba(DARK));
                        for w in [-0.38f32, 0.38] {
                            let q = c + r3 * w - Vec3::Y * 0.3;
                            g.part(Matte).tube(q - r3 * 0.04, q + r3 * 0.04, 0.25, 8, rgba(DARK));
                        }
                    }
                    _ => {
                        // A water tank on blocks, dripping onto the pavement.
                        g.part(Matte).cylinder_capped(p, 0.4, 0.4, 0.25, 1.2, 10, true, true, rgba([0.2, 0.32, 0.55]));
                        g.part(Concrete).boxed(Vec3::new(p.x, 0.12, p.y), Vec3::new(0.7, 0.24, 0.7), yaw, rgba([0.3, 0.3, 0.28]));
                    }
                }
            }
            s += 3.5 + 6.0 * hh;
        }
    }
}

/// The water pipe along the walls on one side of an alley: on the paving,
/// from where there is some to where there is no more, both its ends going
/// down into the ground. [r46-tables] (At shin height and from one end of the
/// street's line to the other, it stuck out over the corner into the lanes of
/// the next street.)
pub(super) fn wall_pipe(g: &mut Geometry, walk: &[Vec2], hw: f32, side: f32, ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    /// How far apart it is asked for, its shortest stretch, how thick.
    const STEP: f32 = 2.0;
    const SHORTEST: f32 = 5.0;
    const R: f32 = 0.05;
    let color = rgba([0.27, 0.28, 0.27]);
    let mut lay = |line: &mut Vec<Vec2>| {
        if path_length(line) >= SHORTEST {
            let at = |p: Vec2, y: f32| Vec3::new(p.x, KERB_H + y, p.y);
            let last = line.len() - 2;
            for (k, w) in line.windows(2).enumerate() {
                g.part(Matte).tube_capped(at(w[0], R), at(w[1], R), R, 6, k == 0, k == last, color);
            }
            for p in [line[0], line[last + 1]] {
                g.part(Matte).tube(at(p, -0.1), at(p, 2.2 * R), 1.25 * R, 6, color);
            }
        }
        line.clear();
    };
    let edge = crate::mesh::offset_path(walk, side * (hw + SIDEWALK - 0.12));
    let (mut line, mut s): (Vec<Vec2>, f32) = (Vec::new(), 0.0);
    for (w, e) in walk.windows(2).zip(edge.windows(2)) {
        let len = w[0].distance(w[1]);
        let n = (len / STEP).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let p = e[0].lerp(e[1], t);
            if !ok(p, s + len * t, side) {
                lay(&mut line);
            } else if line.last().is_none_or(|l| l.distance(p) > 0.01) {
                line.push(p);
            }
        }
        s += len;
    }
    lay(&mut line);
}

/// Afterglow Mile's pavement: lit A-boards at the kerb, vending machines and
/// planters at the wall, bollards with lit tops.
pub(super) fn strip_clutter(g: &mut Geometry, len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    for side in [-1.0f32, 1.0] {
        let mut s = 4.0 + 4.0 * unit(mix(seed, side.to_bits() as u64));
        while s < len - 3.0 {
            let hh = unit(mix(seed ^ 0x57u64, (s.to_bits() as u64) ^ side.to_bits() as u64));
            let kind = (hh * 4.0) as u32;
            let off = if kind == 0 { hw + 1.3 } else { hw + SIDEWALK - 0.5 };
            let (p, d, right) = at(s, side, off);
            if ok(p, s, side) {
                let yaw = d.y.atan2(d.x);
                let out = Vec3::new(-right.x, 0.0, -right.y) * side;
                let a3 = Vec3::new(d.x, 0.0, d.y);
                let warm = [[1.0, 0.45, 0.12], [1.0, 0.18, 0.3], [0.95, 0.25, 0.8], [1.0, 0.75, 0.3]][(hh * 16.0) as usize % 4];
                match kind {
                    0 => {
                        // An A-board, lit both faces, readable by day.
                        let c = Vec3::new(p.x, 0.6, p.y);
                        g.part(Panel).boxed(c, Vec3::new(0.62, 1.1, 0.12), yaw, rgba([0.1, 0.05, 0.06]));
                        for f in [1.0f32, -1.0] {
                            g.part(Glow).decal(c + out * 0.07 * f, a3, Vec3::Y, 0.5, 0.85, out * f, rgba(mul(warm, 1.2)));
                        }
                    }
                    1 => {
                        // A vending machine against the wall, its front lit.
                        let c = Vec3::new(p.x, 0.95, p.y);
                        g.part(Panel).boxed(c, Vec3::new(1.0, 1.9, 0.75), yaw, rgba([0.75, 0.1, 0.12]));
                        g.part(Glow).decal(c + out * 0.38 + Vec3::Y * 0.15, a3, Vec3::Y, 0.8, 1.2, out, rgba(mul([1.0, 0.85, 0.65], 0.9)));
                    }
                    2 => {
                        // A planter with a lit rim.
                        g.part(Concrete).boxed(Vec3::new(p.x, 0.35, p.y), Vec3::new(1.4, 0.7, 0.6), yaw, rgba([0.2, 0.17, 0.17]));
                        g.part(Foliage).boxed(Vec3::new(p.x, 0.85, p.y), Vec3::new(1.2, 0.4, 0.45), yaw, rgba([0.12, 0.3, 0.1]));
                        g.part(Glow).boxed(Vec3::new(p.x, 0.71, p.y), Vec3::new(1.42, 0.03, 0.62), yaw, rgba(mul(warm, 0.8)));
                    }
                    _ => {
                        // Bollards with lit tops at the kerb.
                        // [r46-tables] (Each where there is a curb.)
                        for k in 0..3 {
                            let sk = s + k as f32 * 1.6;
                            let (q, _, _) = at(sk, side, hw + 0.45);
                            if !ok(q, sk, side) {
                                continue;
                            }
                            g.part(Matte).cylinder(q, 0.11, 0.1, 0.0, 0.85, 8, rgba([0.05, 0.05, 0.05]));
                            g.part(Glow).cylinder_capped(q, 0.1, 0.1, 0.85, 0.95, 8, false, true, rgba(mul(warm, 1.3)));
                        }
                    }
                }
            }
            s += 5.0 + 6.0 * hh;
        }
    }
}

/// [r25-stories] The Empire District's pavements and kerbs: fire hydrants,
/// newspaper boxes, rubbish bags, a yellow cab pulled in at the kerb, and
/// now and then an orange-and-white steam stack over a manhole in the road
/// (its top goes to `steam` for the renderer's puffs).
#[allow(clippy::too_many_arguments)]
pub(super) fn grid_clutter(g: &mut Geometry, steam: &mut Vec<Vec3>, len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    const YELLOW: [f32; 3] = [0.95, 0.68, 0.05];
    for side in [-1.0f32, 1.0] {
        let mut s = 3.0 + 5.0 * unit(mix(seed ^ 0xE3, side.to_bits() as u64));
        while s < len - 3.0 {
            let hh = unit(mix(seed ^ 0xE5u64, (s.to_bits() as u64) ^ side.to_bits() as u64));
            let kind = (hh * 10.0) as u32;
            let off = match kind {
                0..=1 => hw + 0.55,
                2..=3 => hw - 1.15,
                4 => hw * 0.45,
                _ => hw + SIDEWALK - 0.6,
            };
            let (p, d, right) = at(s, side, off);
            if ok(p, s, side) {
                let yaw = d.y.atan2(d.x);
                let out = Vec3::new(-right.x, 0.0, -right.y) * side;
                let a3 = Vec3::new(d.x, 0.0, d.y);
                match kind {
                    0..=1 => {
                        // A fire hydrant at the kerb: red or yellow.
                        let col = if hh * 100.0 % 2.0 < 1.0 { [0.62, 0.05, 0.04] } else { YELLOW };
                        let q = p;
                        g.part(Metal).cylinder(q, 0.15, 0.13, 0.0, 0.62, 8, rgba(col));
                        g.part(Metal).cylinder_capped(q, 0.17, 0.08, 0.62, 0.8, 8, false, true, rgba(col));
                        g.part(Metal).boxed(Vec3::new(p.x, 0.45, p.y), Vec3::new(0.42, 0.1, 0.1), yaw, rgba(col));
                    }
                    2..=3 => {
                        // A yellow cab pulled in at the kerb.
                        let c = Vec3::new(p.x, 0.52, p.y);
                        g.part(Metal).boxed(c, Vec3::new(4.6, 0.75, 1.8), yaw, rgba(YELLOW));
                        g.part(Glass).boxed(c + Vec3::Y * 0.6 - a3 * 0.2, Vec3::new(2.3, 0.55, 1.62), yaw, rgba([0.06, 0.07, 0.08]));
                        g.part(Matte).boxed(c + Vec3::Y * 0.02, Vec3::new(4.62, 0.12, 1.82), yaw, rgba([0.04, 0.04, 0.04]));
                        g.part(Glow).boxed(c + Vec3::Y * 0.96 - a3 * 0.2, Vec3::new(0.7, 0.22, 0.3), yaw, rgba([2.8, 2.2, 0.6]));
                        for (fx, fz) in [(1.45f32, 0.86f32), (1.45, -0.86), (-1.45, 0.86), (-1.45, -0.86)] {
                            let w = c - Vec3::Y * 0.2 + a3 * fx + out * fz;
                            g.part(Matte).boxed(w, Vec3::new(0.62, 0.62, 0.2), yaw, rgba([0.03, 0.03, 0.03]));
                        }
                    }
                    4 => {
                        // A steam stack over a manhole: an orange cone with
                        // white bands, steam puffing out of its top.
                        let q = p;
                        g.part(Matte).cylinder(q, 0.5, 0.18, 0.0, 1.9, 10, rgba([0.95, 0.4, 0.05]));
                        for y in [0.55f32, 1.25] {
                            g.part(Matte).cylinder_capped(q, 0.5 - y * 0.17 + 0.02, 0.5 - (y + 0.22) * 0.17 + 0.02, y, y + 0.22, 10, false, false, rgba([0.92, 0.92, 0.9]));
                        }
                        steam.push(Vec3::new(p.x, 1.95, p.y));
                    }
                    5..=6 => {
                        // Newspaper boxes in a row by the wall, their
                        // doors to whoever walks by.
                        for k in 0..3 {
                            let col = [[0.08, 0.16, 0.45], [0.6, 0.07, 0.05], [0.8, 0.76, 0.66], [0.07, 0.3, 0.15]][((hh * 37.0) as usize + k) % 4];
                            crate::props::news_box(g.part(Matte), p + d * (k as f32 * 0.55 - 0.55), KERB_H, -right * side, col);
                        }
                    }
                    _ => {
                        // Trash bags in a heap by the wall, black and gray.
                        for k in 0..4 {
                            let q = p + d * (k as f32 * 0.5 - 0.75) - right * side * (0.15 * (k % 2) as f32);
                            let col = if k % 3 == 0 { [0.3, 0.3, 0.31] } else { [0.03, 0.03, 0.035] };
                            crate::props::trash_bag(g.part(Matte), q, KERB_H, 0.46 + 0.14 * unit(mix(seed ^ 0xBA6, s.to_bits() as u64 + k as u64)), col);
                        }
                    }
                }
            }
            s += 6.0 + 9.0 * hh;
        }
    }
}

// ── puddles ─────────────────────────────────────────────────────────────────

/// Puddles on a run's carriageway and pavements: irregular flat shapes a
/// hair over the surface (the renderer gives them a dark mirror).
/// [r46-tables] On the paving only where there is some (`ok`).
pub(super) fn puddles(m: &mut MeshData, per_100m: f32, len: f32, hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool) {
    let n = (len / 100.0 * per_100m).round() as u32;
    for i in 0..n {
        let h = |k: u64| unit(mix(seed ^ 0x9D, (i as u64) << 8 | k));
        let s = h(1) * len;
        let side = if h(2) < 0.5 { -1.0 } else { 1.0 };
        // Two in three in the gutter or the road, the rest on the paving.
        let (off, y) = if h(3) < 0.66 { (hw - 0.4 - h(4) * hw * 0.8, ASPHALT_Y + 0.012) } else { (hw + 0.6 + h(4) * (SIDEWALK - 1.2), KERB_H + 0.012) };
        let (c, d, right) = at(s, side, off);
        let paved = y > ASPHALT_Y + 0.05;
        if paved && !ok(c, s, side) {
            continue;
        }
        let r = if paved { 0.3 + 0.5 * h(5) } else { 0.5 + 1.0 * h(5) };
        let ring: Vec<Vec2> = (0..9)
            .map(|k| {
                let a = k as f32 / 9.0 * std::f32::consts::TAU;
                let rr = r * (0.6 + 0.5 * h(10 + k as u64));
                c + d * a.cos() * rr * 1.6 + right * a.sin() * rr
            })
            .collect();
        m.ground_polygon(&ring, y, [0.02, 0.022, 0.026, 1.0]);
    }
}

// ── gates ───────────────────────────────────────────────────────────────────

/// A gate over the carriageway at `p` (the street running along `d`, `hw`
/// half its width): the Walled Quarter's rough piers and boards, or
/// Afterglow Mile's lit arch with its name.
pub(super) fn gate(g: &mut Geometry, kind: Gate, p: Vec2, d: Vec2, hw: f32, seed: u64) {
    let right = Vec2::new(-d.y, d.x);
    let r3 = Vec3::new(right.x, 0.0, right.y);
    let d3 = Vec3::new(d.x, 0.0, d.y);
    let yaw = d.y.atan2(d.x);
    let span = hw + 1.2;
    match kind {
        Gate::Walled => {
            let h = 6.2;
            let conc = rgba([0.26, 0.25, 0.24]);
            for s in [-1.0f32, 1.0] {
                let q = p + right * s * span;
                g.part(WornConcrete).boxed(Vec3::new(q.x, h * 0.5, q.y), Vec3::new(1.1, h, 1.1), yaw, conc);
            }
            let top = Vec3::new(p.x, h - 0.5, p.y);
            g.part(Rust).boxed(top, Vec3::new(0.5, 0.6, span * 2.0 + 1.1), yaw, rgba([0.3, 0.16, 0.1]));
            // Boards hung under and over the lintel, hand-painted names.
            let names = ["DR LAU CLINIC", "KAM WING TOOLS", "SUNRISE DENTAL", "HOP KEE RADIO", "WAH FAT METAL", "LUCKY KEY CUT"];
            let n = 3;
            for k in 0..n {
                let t = (k as f32 - (n as f32 - 1.0) * 0.5) * (span * 2.0 / n as f32);
                let hh = unit(mix(seed, k as u64 ^ 0x6A7E));
                let c = top + r3 * t - Vec3::Y * (0.9 + 0.2 * hh);
                let w = span * 2.0 / n as f32 - 0.3;
                let col = [[0.75, 0.62, 0.15], [0.62, 0.1, 0.08], [0.85, 0.85, 0.78], [0.12, 0.35, 0.2]][(hh * 4.0) as usize % 4];
                g.part(WornPanel).boxed(c, Vec3::new(0.08, 0.9, w), yaw, rgba(col));
                let name = names[(mix(seed, k as u64) % names.len() as u64) as usize];
                let ink = if col[0] + col[1] > 1.2 { [0.08, 0.05, 0.04] } else { [0.92, 0.88, 0.75] };
                for f in [1.0f32, -1.0] {
                    words_world(g.part(Matte), c + d3 * 0.05 * f, r3 * -f, d3 * f, w * 0.9, 0.5, name, ink);
                }
            }
            // A dim tube light under the lintel.
            g.part(Glow).tube(top - Vec3::Y * 0.4 - r3 * span * 0.6, top - Vec3::Y * 0.4 + r3 * span * 0.6, 0.03, 4, rgba(mul(FLUORESCENT, 0.9)));
        }
        Gate::Neon => {
            let h = 8.5;
            let black = rgba([0.05, 0.03, 0.05]);
            for s in [-1.0f32, 1.0] {
                let q = p + right * s * span;
                g.part(Matte).boxed(Vec3::new(q.x, h * 0.5, q.y), Vec3::new(0.7, h, 0.7), yaw, black);
                // Lit edges up each post.
                for e in [-1.0f32, 1.0] {
                    let base = Vec3::new(q.x, 0.2, q.y) + d3 * 0.36 * e;
                    g.part(Glow).beam(base, base + Vec3::Y * (h - 0.4), 0.05, rgba(mul([1.0, 0.2, 0.45], 1.6)));
                }
            }
            // The crown: a red board with the name, amber edges, by day and night.
            let top = Vec3::new(p.x, h - 0.9, p.y);
            g.part(Panel).boxed(top, Vec3::new(0.5, 1.8, span * 2.0 + 0.7), yaw, rgba([0.55, 0.05, 0.1]));
            for f in [1.0f32, -1.0] {
                let face = top + d3 * 0.27 * f;
                g.part(Glow).beam(face + Vec3::Y * 0.86 - r3 * span, face + Vec3::Y * 0.86 + r3 * span, 0.06, rgba(mul(AMBER, 1.8)));
                g.part(Glow).beam(face - Vec3::Y * 0.86 - r3 * span, face - Vec3::Y * 0.86 + r3 * span, 0.06, rgba(mul(AMBER, 1.8)));
                words_world(g.part(Glow), face + d3 * 0.01 * f, r3 * -f, d3 * f, span * 1.7, 1.0, "AFTERGLOW MILE", mul([1.0, 0.8, 0.45], 1.6));
            }
        }
    }
}

/// `text` in the logo font's strokes, centred at `centre`, reading along
/// `right` and facing `normal`, as large as fits `w` x `h`.
fn words_world(m: &mut MeshData, centre: Vec3, right: Vec3, normal: Vec3, w: f32, h: f32, text: &str, color: [f32; 3]) {
    use crate::logo::{emit, text_prims, text_w, Ink, Paint, Place, Tess, Type};
    let ty = Type { slant: 0.0, weight: 0.14, underline: false };
    let th = (w / text_w(text, 1.0, ty).max(0.01)).min(h);
    if th < 0.05 {
        return;
    }
    let tw = text_w(text, th, ty);
    let (prims, _) = text_prims(text, -tw * 0.5, -th * 0.5, th, ty, Ink::Brand);
    let mut tess = Tess::default();
    tess.add(&prims);
    let paint = Paint { brand: color, deep: color, accent: color, light: color, dark: color };
    emit(m, &tess, &Place { centre, right, up: Vec3::Y, normal, lift: 0.01 }, &paint, 1.0);
}

/// Draw a run's kit dressing (wires, clutter, puddles) into `dress`: each
/// run's own cell geometry, lifted onto its profile with `lift`.
#[allow(clippy::too_many_arguments)]
pub(super) fn dress_run(kit: &StreetKit, dress: &mut StreetDressing, walk: &[Vec2], hw: f32, seed: u64, at: &dyn Fn(f32, f32, f32) -> (Vec2, Vec2, Vec2), ok: &dyn Fn(Vec2, f32, f32) -> bool, lift: Option<&dyn Fn(Vec2) -> f32>) {
    let len = path_length(walk);
    let mut g = Geometry::default();
    g.lod(Lod::Mid, |g| match kit.wires {
        Wires::Tangle => wire_tangle(g, len, hw, seed, at, ok),
        Wires::Festoons => festoons(g, len, hw, seed, at, ok),
        Wires::None => {}
    });
    let mut steam = Vec::new();
    g.lod(Lod::Near, |g| match kit.clutter {
        Clutter::Alley => alley_clutter(g, walk, len, hw, seed, at, ok),
        Clutter::Strip => strip_clutter(g, len, hw, seed, at, ok),
        Clutter::Grid => grid_clutter(g, &mut steam, len, hw, seed, at, ok),
        Clutter::None => {}
    });
    let mut pud = MeshData::default();
    if kit.puddles > 0.0 {
        puddles(&mut pud, kit.puddles, len, hw, seed, at, ok);
    }
    if let Some(h) = lift {
        for (_, m) in g.meshes_mut() {
            for p in m.positions.iter_mut() {
                p[1] += h(Vec2::new(p[0], p[2]));
            }
        }
        for p in pud.positions.iter_mut() {
            p[1] += h(Vec2::new(p[0], p[2]));
        }
        for p in steam.iter_mut() {
            p.y += h(Vec2::new(p.x, p.z));
        }
    }
    dress.steam.extend(steam);
    if g.parts.iter().any(|m| !m.is_empty()) || g.has_detail() {
        dress.cells.push(g);
    }
    dress.puddles.append(&pud);
}
