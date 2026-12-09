//! [r32-edit] (refactor Step 6.3) What an implement changed in the road
//! network: the pieces added, removed and reshaped, found by where they lie
//! (ids are renumbered by every rebuild), and the ground they touch. The
//! rebuild hands it to what follows the roads (the walkers' reroute, the
//! lanes' carry, the app's street meshes), so each redoes only the area the
//! works touched instead of the whole city.

use super::*;

/// Side of a cell of the touched area, metres.
pub const DIFF_CELL: f32 = 32.0;
/// How far past a changed piece the touched area reaches: a junction's
/// room, the pavements and crossings either side, the lots fronting it.
pub const DIFF_REACH: f32 = 48.0;

/// A piece by its place: both ends (position and level, bits; the lower
/// end first) and what it is.
type PieceKey = ([u32; 6], u8, u8, u16);

fn piece_key(net: &RoadNetwork, s: &Segment) -> PieceKey {
    let (na, nb) = (net.node(s.a), net.node(s.b));
    let ka = [na.pos.x.to_bits(), na.pos.y.to_bits(), na.level.to_bits()];
    let kb = [nb.pos.x.to_bits(), nb.pos.y.to_bits(), nb.level.to_bits()];
    // (Not `bridge`, `viaduct` nor `tunnel`: the rebuild marks them after
    // the diff, from the pieces' place and levels, which are keyed.)
    let flags = (s.kind as u16) | (u16::from(s.ring) << 3) | (u16::from(s.ramp) << 4) | (u16::from(s.full_headroom) << 8) | ((match s.car_only {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }) << 9) | ((s.surface as u16) << 11);
    if ka <= kb {
        ([ka[0], ka[1], ka[2], kb[0], kb[1], kb[2]], s.lanes_fwd, s.lanes_bwd, flags)
    } else {
        ([kb[0], kb[1], kb[2], ka[0], ka[1], ka[2]], s.lanes_bwd, s.lanes_fwd, flags)
    }
}

/// [r32-edit] The change from one road network to the next.
#[derive(Clone, Debug, Default)]
pub struct RoadDiff {
    /// Pieces of the new network with no piece like them in the old one
    /// (new ids).
    pub added: Vec<SegmentId>,
    /// Pieces of the old network gone from the new one, as their ends.
    pub removed: Vec<(Vec2, Vec2)>,
    /// Pieces at the same place whose build changed (lanes, use, deck),
    /// or whose junction did (another piece added or removed at an end):
    /// new ids.
    pub reshaped: Vec<SegmentId>,
    /// Every cell (`DIFF_CELL`) within `DIFF_REACH` of any of them.
    cells: std::collections::HashSet<(i32, i32)>,
    /// Laid from scratch with nothing to compare (a load, a first build):
    /// everything counts as touched.
    pub everything: bool,
}

impl RoadDiff {
    /// Everything changed (no network to compare with).
    pub fn everything() -> Self {
        RoadDiff { everything: true, ..Default::default() }
    }

    /// The change from `old` to `new`.
    pub fn between(old: &RoadNetwork, new: &RoadNetwork) -> Self {
        let mut was: HashMap<PieceKey, u32> = HashMap::with_capacity(old.segments.len());
        let mut was_at: HashMap<([u32; 6], u8, u8), u32> = HashMap::with_capacity(old.segments.len());
        for (_, s) in old.alive_segments() {
            let k = piece_key(old, s);
            *was.entry(k).or_default() += 1;
            *was_at.entry((k.0, 0, 0)).or_default() += 1;
        }
        let mut out = RoadDiff::default();
        let mut kept_at: HashMap<([u32; 6], u8, u8), u32> = HashMap::new();
        for (sid, s) in new.alive_segments() {
            let k = piece_key(new, s);
            match was.get_mut(&k) {
                Some(c) if *c > 0 => {
                    *c -= 1;
                    *kept_at.entry((k.0, 0, 0)).or_default() += 1;
                }
                _ => {
                    // At a place a piece was: reshaped, else new.
                    match was_at.get_mut(&(k.0, 0, 0)) {
                        Some(c) if *c > 0 => {
                            *c -= 1;
                            out.reshaped.push(sid);
                        }
                        _ => out.added.push(sid),
                    }
                }
            }
        }
        // What is left of the old ones went (those reshaped counted once).
        let mut left: HashMap<PieceKey, u32> = was.into_iter().filter(|(_, c)| *c > 0).collect();
        let reshaped_at: Vec<[u32; 6]> = out.reshaped.iter().map(|&s| piece_key(new, new.segment(s)).0).collect();
        let mut reshaped_left: HashMap<[u32; 6], u32> = HashMap::new();
        for k in reshaped_at {
            *reshaped_left.entry(k).or_default() += 1;
        }
        for (sid, s) in old.alive_segments() {
            let k = piece_key(old, s);
            let Some(c) = left.get_mut(&k).filter(|c| **c > 0) else { continue };
            *c -= 1;
            if let Some(r) = reshaped_left.get_mut(&k.0).filter(|r| **r > 0) {
                *r -= 1;
                continue;
            }
            out.removed.push(old.segment_points(sid));
        }
        // Pieces whose junction changed: at a node where a piece came or went.
        let mut ends: Vec<Vec2> = out.added.iter().chain(&out.reshaped).flat_map(|&s| {
            let (a, b) = new.segment_points(s);
            [a, b]
        }).collect();
        ends.extend(out.removed.iter().flat_map(|&(a, b)| [a, b]));
        let ends: std::collections::HashSet<(u32, u32)> = ends.iter().map(|p| (p.x.to_bits(), p.y.to_bits())).collect();
        let listed: std::collections::HashSet<u32> = out.added.iter().chain(&out.reshaped).map(|s| s.0).collect();
        for (sid, s) in new.alive_segments() {
            if listed.contains(&sid.0) {
                continue;
            }
            let at = |n: NodeId| {
                let p = new.node(n).pos;
                ends.contains(&(p.x.to_bits(), p.y.to_bits()))
            };
            if at(s.a) || at(s.b) {
                out.reshaped.push(sid);
            }
        }
        out.reshaped.sort_unstable();
        // The touched cells.
        let mut boxes: Vec<(Vec2, Vec2)> = out.added.iter().chain(&out.reshaped).map(|&s| new.segment_points(s)).collect();
        boxes.extend(out.removed.iter().copied());
        for (a, b) in boxes {
            out.mark(a.min(b) - Vec2::splat(DIFF_REACH), a.max(b) + Vec2::splat(DIFF_REACH));
        }
        out
    }

    fn cell(p: Vec2) -> (i32, i32) {
        ((p.x / DIFF_CELL).floor() as i32, (p.y / DIFF_CELL).floor() as i32)
    }

    /// Count the box `lo`..`hi` as touched.
    pub fn mark(&mut self, lo: Vec2, hi: Vec2) {
        let (c0, c1) = (Self::cell(lo), Self::cell(hi));
        if (c1.0 as i64 - c0.0 as i64 + 1) * (c1.1 as i64 - c0.1 as i64 + 1) > 1 << 22 {
            self.everything = true;
            return;
        }
        for x in c0.0..=c1.0 {
            for y in c0.1..=c1.1 {
                self.cells.insert((x, y));
            }
        }
    }

    /// Nothing changed.
    pub fn is_empty(&self) -> bool {
        !self.everything && self.added.is_empty() && self.removed.is_empty() && self.reshaped.is_empty() && self.cells.is_empty()
    }

    /// Whether the box `lo`..`hi` meets the touched area.
    pub fn touches_box(&self, lo: Vec2, hi: Vec2) -> bool {
        if self.everything {
            return true;
        }
        if self.cells.is_empty() {
            return false;
        }
        let (c0, c1) = (Self::cell(lo), Self::cell(hi));
        if (c1.0 as i64 - c0.0 as i64 + 1) * (c1.1 as i64 - c0.1 as i64 + 1) > 4096 {
            return true;
        }
        (c0.0..=c1.0).any(|x| (c0.1..=c1.1).any(|y| self.cells.contains(&(x, y))))
    }

    /// Whether `p` lies in the touched area.
    pub fn touches(&self, p: Vec2) -> bool {
        self.everything || self.cells.contains(&Self::cell(p))
    }

    /// [r33-edit] The box round every touched cell (None: no cell; with
    /// `everything` it says nothing).
    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut out: Option<(Vec2, Vec2)> = None;
        for &(x, y) in &self.cells {
            let (lo, hi) = (Vec2::new(x as f32, y as f32) * DIFF_CELL, Vec2::new(x as f32 + 1.0, y as f32 + 1.0) * DIFF_CELL);
            out = Some(out.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
        out
    }

    /// How many cells it touches (for the probes).
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }
}

#[cfg(any(test, feature = "probes"))]
thread_local! {
    /// [r33-edit] Tests and probes: everything that follows the roads is
    /// rebuilt whole (as `RoadDiff::everything()`), to compare with.
    static FULL_REBUILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [r33-edit] Tests and probes: rebuild everything that follows the roads
/// whole on this thread while `on` (the incremental rebuilds compared with
/// it: `World::incremental_vs_full`).
#[cfg(any(test, feature = "probes"))]
pub fn set_full_rebuild(on: bool) -> bool {
    FULL_REBUILD.with(|f| f.replace(on))
}

/// [r33-edit] Whether the incremental rebuilds are switched off (tests and
/// probes only; always false in the game).
#[inline]
pub fn full_rebuild() -> bool {
    #[cfg(any(test, feature = "probes"))]
    {
        FULL_REBUILD.with(|f| f.get())
    }
    #[cfg(not(any(test, feature = "probes")))]
    {
        false
    }
}
