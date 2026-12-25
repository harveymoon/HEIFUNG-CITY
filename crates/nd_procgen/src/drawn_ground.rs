//! [r16-ground] The one answer to "how high is the ground here" for
//! anything the renderer sets on it: people, props, fire crews, camps,
//! vents, marks, lots and parks laid on the ground.
//!
//! Two heights exist on purpose:
//! - the **sim's** ground, `World::ground_height` (the built ground: a 4 m
//!   raster graded to the ways and lots, read bilinearly), with
//!   `World::surface_height` / `surface_height_near` adding decks and the
//!   water and `World::car_height_at` / `road_height` the ways. The sim
//!   decides with these (grades, pads, flooding, what a walker can reach);
//!   they never change for the renderer's sake.
//! - the **drawn** ground: the landscape mesh (`terrain::LandscapeTiles`)
//!   samples the sim's ground only every 8 m and runs straight between,
//!   held down under the streets and cut out under levelled lots, benches,
//!   pits and covered shore (each of those drawn from the sim's own heights
//!   by its own mesh). On a hillside the two part by up to metres between
//!   the 8 m vertices (`examples/ground_height_probe.rs` counts it):
//!   walkers, props and crews set at the sim's height floated over the
//!   slope or sank into it.
//!
//! [`DrawnGround`] is the second: the mesh's own triangles where the mesh is
//! what shows, the sim's ground where another surface is drawn from it (a
//! cut-out lot's floor, a street's carriageway and pavement, a bench). The
//! renderer installs the one it draws ([`install`]); [`height`], [`near`]
//! and [`lie`] answer from it for that world and fall back to the sim's
//! answer anywhere else (headless, a preview world, before the first draw).
//! `nd_procgen::terrain::terrain_height` is neither: it is the flat map's
//! natural landscape the sim's ground is graded from. `World::ground_at`
//! (industry) is not a height at all but the soil (fertility, oil, rock).

use crate::holes::HoleSet;
use crate::lot_ground::Seams;
use glam::Vec2;
use nd_sim::landscape::LotFloor;
use nd_sim::World;
use std::sync::{Arc, RwLock};

/// The drawn landscape ground: the mesh's vertex heights as drawn (held
/// under the streets), the sim's at the same vertices (to tell which were
/// held), and the holes cut through it.
pub struct DrawnGround {
    half: f32,
    cell: f32,
    n: usize,
    raw: Vec<f32>,
    kept: Vec<f32>,
    holes: HoleSet,
    /// Every levelled lot's outline and floor (`lot_ground::lot_floor`),
    /// binned by 32 m square.
    lots: Vec<(Vec<Vec2>, LotFloor)>,
    lot_bins: std::collections::HashMap<(i32, i32), Vec<u32>>,
    /// [r45-homes] The strips between them that lie level with one.
    strips: Arc<Seams>,
    /// The world it was drawn for: its landscape's version base (a loaded
    /// or new city has a new one; the sim thread's copies keep it) and its
    /// land's half size.
    key: (u64, u32),
}

/// How far the mesh's vertices sit under the sim's ground
/// (`terrain::landscape_heights`).
const DRAWN_UNDER: f32 = 0.08;

fn key_of(w: &World) -> (u64, u32) {
    (w.landscape.version() >> 32, w.landscape.land_half().to_bits())
}

impl DrawnGround {
    /// From the mesh's own heights (`raw`: the sim's ground at each vertex,
    /// `kept`: as drawn) on an `n` by `n` grid of `cell` from `-half`.
    pub(crate) fn from_grid(w: &World, half: f32, cell: f32, n: usize, (raw, kept): (Vec<f32>, Vec<f32>), holes: HoleSet, strips: Arc<Seams>) -> Self {
        let (lots, lot_bins) = lot_floors(w);
        Self { half, cell, n, raw, kept, holes, lots, lot_bins, strips, key: key_of(w) }
    }

    /// The ground the renderer draws for `w` at the 8 m cell, built afresh
    /// (probes, tests; the game takes it from its tiles).
    pub fn new(w: &World) -> Self {
        crate::terrain::drawn_ground(w, crate::lot_ground::LAND_CELL)
    }

    /// Is the ground mesh cut out at `p`, for a quay, a bank, a lot?
    pub fn is_cut(&self, p: Vec2) -> bool {
        self.holes.contains(p)
    }

    /// [r44-ground] A number for the ground in the square `lo`..`hi`: while
    /// it is the same, whatever was set on the ground there still lies on it
    /// (the mesh's heights, the lots' floors, the holes and the ways, whose
    /// own surfaces show in them).
    pub fn mark(&self, w: &World, lo: Vec2, hi: Vec2) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let at = |v: f32| ((v + self.half) / self.cell).clamp(0.0, self.n.saturating_sub(1) as f32);
        for j in at(lo.y).floor() as usize..=at(hi.y).ceil() as usize {
            for i in at(lo.x).floor() as usize..=at(hi.x).ceil() as usize {
                let k = j * self.n + i;
                (self.raw[k].to_bits(), self.kept[k].to_bits()).hash(&mut h);
            }
        }
        let point = |p: &Vec2| (p.x.to_bits(), p.y.to_bits());
        let b = |v: f32| (v / LOT_BIN).floor() as i32;
        let mut lots: Vec<u32> = (b(lo.y)..=b(hi.y)).flat_map(|j| (b(lo.x)..=b(hi.x)).map(move |i| (i, j))).filter_map(|k| self.lot_bins.get(&k)).flatten().copied().collect();
        lots.sort_unstable();
        lots.dedup();
        let strips = self.strips.near(lo, hi).map(|s| (&s.outline, &s.floor));
        for (poly, floor) in lots.iter().map(|&k| &self.lots[k as usize]).map(|(p, f)| (p, f)).chain(strips) {
            poly.iter().for_each(|p| point(p).hash(&mut h));
            (floor.pad.to_bits(), floor.step.map(|s| s.back.to_bits()), floor.grade.as_ref().map(|g| g.key())).hash(&mut h);
        }
        for k in self.holes.near((lo, hi)) {
            self.holes.holes[k as usize].iter().for_each(|p| point(p).hash(&mut h));
        }
        let mut ways: Vec<nd_sim::SegmentId> = w.roads.segments_in_box(lo, hi).collect();
        ways.sort_unstable();
        ways.dedup();
        for sid in ways {
            let Some(s) = w.roads.try_segment(sid) else { continue };
            let (a, b) = w.roads.segment_points(sid);
            (point(&a), point(&b), s.corridor_half_width().to_bits(), [0.0, 0.5, 1.0].map(|t| w.road_height(sid, t).to_bits())).hash(&mut h);
        }
        h.finish()
    }

    fn fits(&self, w: &World) -> bool {
        self.key == key_of(w) && self.n >= 2
    }

    /// The floor of the levelled lot `p` is in, if any: `Some(None)` on
    /// a lot's edge (within [`LOT_EDGE`]), where which floor is meant is
    /// the caller's (a lot's own mesh, or its neighbour's).
    fn lot_floor(&self, p: Vec2) -> Option<Option<f32>> {
        let b = |v: f32| (v / LOT_BIN).floor() as i32;
        let v = self.lot_bins.get(&(b(p.x), b(p.y)))?;
        let mut inside = None;
        for (poly, floor) in v.iter().map(|&k| &self.lots[k as usize]) {
            let edge = (0..poly.len()).any(|i| nd_sim::roads::project_on_segment(p, poly[i], poly[(i + 1) % poly.len()]).1.distance(p) < LOT_EDGE);
            if edge {
                // (A shared ground runs on from one plot to the next.)
                return Some(floor.grade.as_ref().map(|g| g.at(p)));
            }
            if inside.is_none() && nd_sim::geom::point_in_polygon(p, poly) {
                inside = Some(floor.at(p));
            }
        }
        inside.map(Some)
    }

    /// The ground as drawn at `p` (see the module notes).
    pub fn height(&self, w: &World, p: Vec2) -> f32 {
        if !w.relief || !self.fits(w) {
            return w.ground_height(p);
        }
        // [r45-homes] A strip between two of them: its own.
        if let Some(z) = self.strips.floor_at(p) {
            return z;
        }
        // A levelled lot: its floor, to its edge (cut out of the mesh and
        // capped there, or with the mesh within `CUT_FROM` of it). The
        // sim's 4 m raster runs a slope over the last cell to a
        // neighbour's pad or the hill, where a wall is drawn.
        match self.lot_floor(p) {
            Some(Some(f)) => return f,
            // On the edge: the sim's ground, as before.
            Some(None) => return w.ground_height(p),
            None => {}
        }
        // Other holes (benches, pits, covered shore): their own meshes
        // follow the sim's ground.
        // [r19-flagsR] A street through a bench: at its own height.
        if self.holes.contains(p) {
            return street_surface(w, p).map_or_else(|| w.ground_height(p), |(z, _)| z);
        }
        let fx = (p.x + self.half) / self.cell;
        let fy = (p.y + self.half) / self.cell;
        let (i, j) = (fx.floor() as i64, fy.floor() as i64);
        if i < 0 || j < 0 || i as usize + 1 >= self.n || j as usize + 1 >= self.n {
            return w.ground_height(p);
        }
        let (i, j) = (i as usize, j as usize);
        let (u, v) = (fx - i as f32, fy - j as f32);
        let n = self.n;
        // The triangles a-c-b and b-c-d, split along b-c as drawn.
        let (ka, kb, kc, kd) = (j * n + i, j * n + i + 1, (j + 1) * n + i, (j + 1) * n + i + 1);
        let tri = if u + v <= 1.0 { [ka, kb, kc] } else { [kd, kc, kb] };
        // A street holds this triangle down: on its carriageway or
        // pavement the street's own surface shows, drawn at the sim's.
        // [r19-flagsR] (PF2) At the street's own height (`road_height`),
        // as its carriageway and pavement are drawn, not the sim's 4 m
        // raster, which runs its slope down to a lower lot's pad over the
        // pavement's last cell: walkers on a pavement beside a car park
        // 0.8 m below the street stood waist-deep in it.
        let held = tri.iter().any(|&k| self.kept[k] < self.raw[k] - 1e-4);
        let h = |k: usize| self.kept[k] + DRAWN_UNDER;
        let mesh = if u + v <= 1.0 {
            h(ka) + (h(kb) - h(ka)) * u + (h(kc) - h(ka)) * v
        } else {
            h(kd) + (h(kc) - h(kd)) * (1.0 - u) + (h(kb) - h(kd)) * (1.0 - v)
        };
        // [r45-polish] And where a street runs on a bank over a mesh that
        // needed no holding down: beside a beach a taco van stood in the road
        // to its roof, and the people in its queue to the knees.
        street_surface(w, p).filter(|(z, _)| held || *z > mesh).map_or(mesh, |(z, _)| z)
    }

    /// The drawn ground, or the water's surface over it.
    fn ground_or_water(&self, w: &World, p: Vec2) -> f32 {
        let g = self.height(w, p);
        if !w.landscape.is_flat() && w.landscape.is_water(p) { g.max(nd_sim::landscape::WATER_LEVEL) } else { g }
    }

    /// `World::surface_height_near` on the drawn ground: the surface at
    /// `p` nearest the height `hint`, the ground or a deck over it.
    pub fn near(&self, w: &World, p: Vec2, hint: f32) -> f32 {
        if !w.relief {
            return 0.0;
        }
        let ground = self.ground_or_water(w, p);
        w.ground.decks_at(p).into_iter().fold(ground, |best, z| if (z - hint).abs() < (best - hint).abs() { z } else { best })
    }

    /// [r44-ground] The top surface at `p` as drawn
    /// (`World::surface_height` on the drawn ground): a deck over it, or the
    /// ground or the water.
    pub fn surface(&self, w: &World, p: Vec2) -> f32 {
        if !w.relief {
            return 0.0;
        }
        w.ground.deck_at(p).unwrap_or_else(|| self.ground_or_water(w, p))
    }

    /// Where something is laid on the ground at `p`: the drawn ground,
    /// under a viaduct still the ground (over the water, a bridge deck is
    /// the nearest surface).
    pub fn lie(&self, w: &World, p: Vec2) -> f32 {
        let g = self.height(w, p);
        self.near(w, p, g)
    }
}

const LOT_BIN: f32 = 32.0;

/// Metres from a lot's edge within which a point is on it.
const LOT_EDGE: f32 = 0.25;

/// The levelled lots as `lot_ground` floors them: every lot with a pad but
/// a bare park or a strip mine's pit.
#[allow(clippy::type_complexity)]
fn lot_floors(w: &World) -> (Vec<(Vec<Vec2>, LotFloor)>, std::collections::HashMap<(i32, i32), Vec<u32>>) {
    let mut lots = Vec::new();
    let mut bins: std::collections::HashMap<(i32, i32), Vec<u32>> = std::collections::HashMap::new();
    if !w.relief || w.landscape.is_flat() {
        return (lots, bins);
    }
    let pits = crate::holes::holed_lots(w);
    let b = |v: f32| (v / LOT_BIN).floor() as i32;
    for (id, l) in w.lots.iter() {
        if l.polygon.len() < 3 || crate::lot_ground::lies_on_mesh(w, id, l) || pits.contains(&id) {
            continue;
        }
        let Some(floor) = crate::lot_ground::lot_floor(w, id) else { continue };
        let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
        let k = lots.len() as u32;
        for j in b(lo.y)..=b(hi.y) {
            for i in b(lo.x)..=b(hi.x) {
                bins.entry((i, j)).or_default().push(k);
            }
        }
        lots.push((l.polygon.clone(), floor));
    }
    (lots, bins)
}

/// Is `p` on the carriageway or pavement of a street on the ground (one
/// that holds the mesh down, `terrain::street_hold_reach`)?
#[cfg(test)]
fn on_street(w: &World, p: Vec2) -> bool {
    street_surface(w, p).is_some()
}

/// [r19-flagsR] The street on the ground at `p` (one that holds the mesh down), if
/// any: the height its carriageway and pavement are drawn from (the
/// nearest one's `road_height`) and whether `p` is on its pavement rather
/// than its carriageway.
pub fn street_surface(w: &World, p: Vec2) -> Option<(f32, bool)> {
    let r = Vec2::splat(nd_sim::roads::PAVEMENT_REACH_MAX);
    let mut best: Option<(f32, f32, bool)> = None;
    for sid in w.roads.segments_in_box(p - r, p + r) {
        let Some(s) = w.roads.try_segment(sid) else { continue };
        if s.is_rail() || s.bridge || s.viaduct || s.tunnel {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
        let d = q.distance(p);
        if d <= s.half_width() + nd_sim::zoning::SIDEWALK && best.is_none_or(|(bd, _, _)| d < bd) {
            best = Some((d, w.road_height(sid, t), s.is_street() && d > s.half_width()));
        }
    }
    best.map(|(_, z, pave)| (z, pave))
}

static CURRENT: RwLock<Option<Arc<DrawnGround>>> = RwLock::new(None);
static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The renderer's drawn ground, from now on the answer for its world.
pub fn install(d: DrawnGround) {
    if let Ok(mut c) = CURRENT.write() {
        *c = Some(Arc::new(d));
        SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Forget the installed ground (a flat map draws none).
pub fn clear() {
    if let Ok(mut c) = CURRENT.write() {
        if c.take().is_some() {
            SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// [r44-ground] For tests, which all share the one installed ground: `w`'s,
/// installed until this is let go, the next test waiting for it.
#[doc(hidden)]
pub struct TestGround(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

impl TestGround {
    pub fn of(w: &World) -> Self {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let it = TestGround(ONE.lock().unwrap_or_else(|e| e.into_inner()));
        it.again(w);
        it
    }

    /// `w` changed: its ground drawn again.
    pub fn again(&self, w: &World) {
        install(DrawnGround::new(w));
    }
}

impl Drop for TestGround {
    fn drop(&mut self) {
        clear();
    }
}

/// Bumped whenever the installed ground changes: whatever was set on the
/// old one is set again.
pub fn serial() -> u64 {
    SERIAL.load(std::sync::atomic::Ordering::Relaxed)
}

/// The installed drawn ground if it was drawn for `w`. Take it once for a
/// loop over many things.
pub fn current(w: &World) -> Option<Arc<DrawnGround>> {
    CURRENT.read().ok().and_then(|c| c.as_ref().filter(|d| d.fits(w)).cloned())
}

/// The ground as drawn at `p` (the sim's ground where nothing is drawn
/// for `w`).
pub fn height(w: &World, p: Vec2) -> f32 {
    current(w).map_or_else(|| w.ground_height(p), |d| d.height(w, p))
}

/// The drawn surface at `p` nearest `hint` (`World::surface_height_near`).
pub fn near(w: &World, p: Vec2, hint: f32) -> f32 {
    current(w).map_or_else(|| w.surface_height_near(p, hint), |d| d.near(w, p, hint))
}

/// The top surface at `p` as drawn (see [`DrawnGround::surface`]): what a
/// tool's preview or an overlay is laid on.
pub fn surface(w: &World, p: Vec2) -> f32 {
    current(w).map_or_else(|| w.surface_height(p), |d| d.surface(w, p))
}

/// Where something is laid on the ground at `p` (see [`DrawnGround::lie`]).
pub fn lie(w: &World, p: Vec2) -> f32 {
    current(w).map_or_else(|| w.surface_height_near(p, w.ground_height(p)), |d| d.lie(w, p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Palette;

    fn built_demo() -> World {
        let mut w = World::new(nd_sim::WorldConfig::default());
        nd_sim::scenarios::demo_district(&mut w);
        let empty: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.park.is_none()).map(|(id, _)| id).collect();
        for l in empty {
            w.build_on(l);
        }
        w
    }

    /// [r45-polish] Nobody stands lower in a street than its surface is drawn,
    /// on a bank over the ground beside it either.
    #[test]
    fn a_street_on_a_bank_carries_who_is_on_it() {
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..Default::default() });
        nd_sim::scenarios::demo_district(&mut w);
        let d = DrawnGround::new(&w);
        let (mut tried, mut banks) = (0, 0);
        for (sid, s) in w.roads.alive_segments() {
            if s.is_rail() || s.bridge || s.viaduct || s.tunnel {
                continue;
            }
            let (a, b) = w.roads.segment_points(sid);
            let across = (b - a).normalize_or_zero().perp();
            for k in 1..20 {
                for off in [-1.0f32, -0.6, 0.0, 0.6, 1.0] {
                    let p = a.lerp(b, k as f32 / 20.0) + across * (off * (s.half_width() + nd_sim::zoning::SIDEWALK - 0.4));
                    let Some((z, _)) = street_surface(&w, p) else { continue };
                    if d.lot_floor(p).is_some() || d.holes.contains(p) || d.strips.floor_at(p).is_some() {
                        continue;
                    }
                    let h = d.height(&w, p);
                    assert!(h > z - 0.02, "at {p}: {:.2} m under the street", z - h);
                    tried += 1;
                    banks += (w.landscape.height(p) < z - 0.5) as u32;
                }
            }
        }
        assert!(tried > 500 && banks > 20, "{tried} places, {banks} on a bank");
    }

    /// [r16-ground] Wherever the ground mesh is what shows (no lot, hole or
    /// street there), the drawn ground is the mesh's own triangle; inside a
    /// levelled lot it is the lot's floor, edge to edge; and the answer
    /// stays the sim's for another world or with nothing installed.
    #[test]
    fn the_drawn_ground_is_the_mesh_and_the_lot_floors() {
        let w = built_demo();
        assert!(w.relief);
        let d = DrawnGround::new(&w);
        let mesh = crate::terrain::build_landscape_terrain(&w, &Palette::default(), crate::lot_ground::LAND_CELL);
        let mut checked = 0;
        for t in mesh.indices.chunks_exact(3).step_by(13) {
            let p: Vec<glam::Vec3> = t.iter().map(|&i| glam::Vec3::from(mesh.positions[i as usize])).collect();
            let c = (p[0] + p[1] + p[2]) / 3.0;
            let q = Vec2::new(c.x, c.z);
            if d.lot_floor(q).is_some() || d.holes.contains(q) || on_street(&w, q) {
                continue;
            }
            let h = d.height(&w, q);
            assert!((h - (c.y + DRAWN_UNDER)).abs() < 0.02, "at ({:.1},{:.1}): mesh {:.2}, drawn {h:.2}", q.x, q.y, c.y);
            checked += 1;
        }
        assert!(checked > 200, "checked {checked}");
        // Lots: the floor, also where the sim's raster slopes to the edge.
        let mut lots = 0;
        for (id, l) in w.lots.iter() {
            let Some(LotFloor { pad, step: None, grade: None }) = crate::lot_ground::lot_floor(&w, id) else { continue };
            if l.park.is_some() || l.polygon.len() < 3 {
                continue;
            }
            let c = l.center;
            for v in &l.polygon {
                // A metre in from each corner.
                let q = *v + (c - *v).normalize_or_zero() * 1.0;
                if l.contains(q) && d.lot_floor(q) == Some(Some(pad)) {
                    assert_eq!(d.height(&w, q), pad);
                    lots += 1;
                }
            }
        }
        assert!(lots > 20, "lot corners checked {lots}");
        // Another world (a fresh landscape) gets the sim's answer.
        let other = built_demo();
        let p = Vec2::new(500.0, 500.0);
        let _drawn = TestGround::of(&w);
        assert!(current(&w).is_some());
        assert!(current(&other).is_none());
        assert_eq!(height(&other, p), other.ground_height(p));
    }

    /// [r19-flagsR] (PF2) On a street's pavement the drawn ground is the
    /// street's own height (its pavement is drawn from `road_height`), not
    /// the sim's raster, which can run down to a lower lot over it; and
    /// the pavement is told from the carriageway.
    #[test]
    fn on_a_pavement_the_ground_is_the_streets_height() {
        let w = built_demo();
        let d = DrawnGround::new(&w);
        let (mut pave, mut road) = (0, 0);
        for (sid, s) in w.roads.alive_segments() {
            if !s.is_street() || s.bridge || s.viaduct || s.tunnel {
                continue;
            }
            let (a, b) = w.roads.segment_points(sid);
            let n = (b - a).normalize_or_zero().perp();
            let mid = (a + b) * 0.5;
            let z = w.road_height(sid, 0.5);
            let on_pave = mid + n * (s.half_width() + nd_sim::zoning::SIDEWALK * 0.5);
            let inland = w.landscape.land_half() - 2.0 * crate::lot_ground::LAND_CELL;
            if on_pave.x.abs() > inland || on_pave.y.abs() > inland || d.lot_floor(on_pave).is_some() {
                continue;
            }
            if let Some((h, true)) = street_surface(&w, on_pave) {
                if (h - z).abs() < 1e-3 {
                    pave += 1;
                    let g = d.height(&w, on_pave);
                    assert!((g - z).abs() < 1e-3 || (g - w.ground_height(on_pave)).abs() > 1e-3 || (z - w.ground_height(on_pave)).abs() < 1e-3, "pavement at ({:.1},{:.1}): street {z:.2}, drawn {g:.2}", on_pave.x, on_pave.y);
                }
            }
            if let Some((h, false)) = street_surface(&w, mid) {
                road += usize::from((h - z).abs() < 1e-3);
            }
        }
        assert!(pave > 10 && road > 10, "pavements {pave}, carriageways {road}");
    }

    /// [r44-ground] What a preview is laid on is the ground as drawn, in a
    /// gully meters under the ground the city builds on; a deck over it still
    /// carries it.
    #[test]
    fn previews_lie_on_the_drawn_ground() {
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams { relief: 1.0, ..nd_sim::LandscapeParams::preset(nd_sim::LandscapePreset::RiverValley, 11) }, ..nd_sim::WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        let d = DrawnGround::new(&w);
        let dry = |p: &Vec2| !w.landscape.is_water(*p) && !d.is_cut(*p);
        let deep = (0..40_000).map(|k| Vec2::new((k % 200) as f32 * 15.0 - 1500.0, (k / 200) as f32 * 15.0 - 1500.0)).filter(dry).max_by(|a, b| (w.surface_height(*a) - d.surface(&w, *a)).total_cmp(&(w.surface_height(*b) - d.surface(&w, *b)))).unwrap();
        assert!(w.surface_height(deep) - d.surface(&w, deep) > 1.5, "no gully");
        assert_eq!(d.surface(&w, deep), d.height(&w, deep));
    }
}
