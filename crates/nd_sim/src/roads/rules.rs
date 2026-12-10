//! The rules a road drawn must keep: why it is refused (it meets the
//! railway off grade, cuts or fills too deep, or crosses a way at a height
//! that is neither a junction nor clear of it) and what it is warned about
//! (steep legs, cuttings and fills, sharp turns, awkward crossings). One
//! place: `World::plan_road` (the Road tool, the remote API and the
//! hologram) and the project check ask these.

use super::{RoadKind, SegmentId};
use crate::landscape::UNDERPASS_CLEARANCE;
use crate::world::water::{land_grade, land_grade_label, way_grade, LOCAL_STREET_GRADE};
use crate::world::World;
use glam::Vec2;

impl World {
    /// Legs (by their first point) of a road drawn along `points` at
    /// `levels` that rise or fall faster than its grade, counting only legs
    /// with an end off the ground (the land's own slopes are eased as ever).
    pub fn steep_legs(&self, points: &[Vec2], levels: &[f32], kind: RoadKind) -> Vec<usize> {
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
        let grade = way_grade(kind);
        (0..points.len().saturating_sub(1))
            .filter(|&i| {
                let len = points[i].distance(points[i + 1]);
                len >= 0.5 && (lv(i) != 0.0 || lv(i + 1) != 0.0) && (z(i + 1) - z(i)).abs() / len > grade + 1e-3
            })
            .collect()
    }

    /// Where the drawn road (`points` with a level each, of `kind`) would be
    /// steeper than its grade allows, or cross another way at an awkward
    /// height: one warning per problem, for the Road tool and the API.
    /// Steep legs are still built: the end on the ground is raised (or
    /// lowered) until the grade holds, which takes ground beside it.
    /// [pt-visual] See `TERRAIN_FIT_WARN`.
    pub fn road_grade_warnings(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Vec<String> {
        let kind = spec.kind;
        let mut out = Vec::new();
        if points.len() < 2 {
            return out;
        }
        // [r4-ramp] Judged as the network lays it: an end on a road at
        // that road's height (a ramp from a viaduct to a street climbs the
        // deck's height, whatever level its end was drawn at).
        let (points, levels) = self.roads.as_built(points, levels, kind);
        let (points, levels) = (&points[..], &levels[..]);
        let land = &self.landscape;
        let floor = if land.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let lv = |i: usize| levels.get(i).copied().unwrap_or(0.0);
        let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
        let grade = way_grade(kind);
        for i in self.steep_legs(points, levels, kind) {
            let len = points[i].distance(points[i + 1]);
            let g = (z(i + 1) - z(i)).abs() / len;
            let rise = (z(i + 1) - z(i)).abs();
            let need = rise / grade;
            // [r4-ramp] How long a ramp the height wants at the grade.
            out.push(format!(
                "too steep between points {} and {}: {:.0}% over {:.0} m (at most {:.0}%): a ramp needs {:.0} m for {:.0} m at {:.0}%",
                i + 1,
                i + 2,
                g * 100.0,
                len,
                grade * 100.0,
                need,
                rise,
                grade * 100.0
            ));
        }
        // [pt-visual] Fitting the land (F31): an at-grade leg over ground
        // that climbs or falls far faster than the grade will be cut deep
        // into the hill or stand high on a fill; a motorway turning sharply
        // makes the strange corners an interchange should not have.
        let highway = spec.laying().highway;
        if !land.is_flat() && kind != RoadKind::Path {
            for i in 0..points.len() - 1 {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let e = self.leg_earthwork(points[i], points[i + 1], z(i), z(i + 1), spec);
                if e.abs() >= TERRAIN_FIT_WARN && e.abs() < TERRAIN_REFUSE {
                    out.push(format!(
                        "between points {} and {} it {} up to {:.0} m: it will run in a walled {}; follow the slope, or use a {} there",
                        i + 1,
                        i + 2,
                        if e > 0.0 { "cuts into the land" } else { "stands above the land" },
                        e.abs(),
                        if e > 0.0 { "cutting" } else { "fill" },
                        if e > 0.0 { "tunnel" } else if highway { "viaduct" } else { "bridge" },
                    ));
                }
            }
        }
        // [r4-hillside] Land steeper than the way's kind takes: said with
        // what to do (a zig-zag, a stair street) rather than left to show
        // as cuttings and fills.
        if !land.is_flat() && kind != RoadKind::Rail {
            let limit = land_grade(spec);
            let eased = self.eased_profile(points, levels, spec);
            for i in 0..points.len() - 1 {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let g = self.land_climb(points[i], points[i + 1]);
                // [r22-hills] A hairpin's short bend eased onto a bench within the grade.
                if g > limit + 0.005 && self.benched_climb(points, eased.as_deref(), i, spec).is_none() {
                    let what = land_grade_label(spec);
                    let tail = match kind {
                        RoadKind::Path => "it will run on a bench cut into the slope; zig-zag up it (the Road pane's way up)".to_string(),
                        _ if limit < LOCAL_STREET_GRADE => format!("it will be eased onto cuttings and fills; zig-zag up the slope (the Road pane's way up), or use a local street (to {:.0}%)", LOCAL_STREET_GRADE * 100.0),
                        _ => "it will be eased onto cuttings and fills; zig-zag up the slope (the Road pane's way up), or make it a stair street: a path, which climbs in flights of steps and fronts homes".to_string(),
                    };
                    out.push(format!("between points {} and {} the land climbs {:.0}%: steeper than {what} takes ({:.0}% at most); {tail}", i + 1, i + 2, g * 100.0, limit * 100.0));
                }
            }
        }
        if highway || kind == RoadKind::Rail {
            for i in 1..points.len().saturating_sub(1) {
                let (u, v) = ((points[i] - points[i - 1]).normalize_or_zero(), (points[i + 1] - points[i]).normalize_or_zero());
                let turn = u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
                if turn > SHARP_TURN_WARN {
                    out.push(format!("turns {turn:.0}° at point {}: a {} wants a curve (C) or gentler bends (at most {SHARP_TURN_WARN:.0}° per point)", i + 1, if highway { "highway" } else { "railway" }));
                }
            }
        }
        // Crossings at a height that is neither a junction nor a flyover.
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let (p0, p1) = self.roads.segment_points(sid);
                let Some((t, u)) = crate::roads::segment_intersection(a, b, p0, p1) else { continue };
                let s = self.roads.segment(sid);
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                let theirs = self.roads.segment_level(sid, u);
                let gap = (mine - theirs).abs();
                // Off-grade railway crossings are refused: said once below.
                if rail_crossing_refusal(kind, s.kind, highway, mine, s.is_highway(), theirs).is_some() {
                    continue;
                } else if !crate::roads::grade_separated(highway, mine, s.is_highway(), theirs) && gap >= 1.0 {
                    out.push(format!("meets a road {gap:.0} m below or above it at grade: raise or lower it {:.1} m more to pass over or under ({UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)", UNDERPASS_CLEARANCE - gap, crate::landscape::HEADROOM));
                } else if crate::roads::grade_separated(highway, mine, s.is_highway(), theirs) && gap > 0.0 && gap < UNDERPASS_CLEARANCE && (mine != 0.0 && theirs != 0.0) {
                    out.push(format!("only {gap:.1} m clear of the road it crosses (needs {UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)", crate::landscape::HEADROOM));
                }
            }
        }
        out.extend(self.road_refusal(points, levels, spec));
        out.dedup();
        out
    }

    /// Why a road drawn along `points` at `levels` cannot be built, if it
    /// cannot: it meets the railway at a height that is neither at grade
    /// nor clear of it. Such a crossing used to be built as a level
    /// crossing at the road's height: the junction node took the road's
    /// level, so a portal ramp halfway down to a tunnel dragged the track
    /// down into its cutting (and a ramp up to a viaduct hoisted it).
    /// The Road tool and the API refuse it instead, saying what would work.
    pub fn road_refusal(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec) -> Option<String> {
        let kind = spec.kind;
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let highway = spec.laying().highway;
        // [pt-visual] F31: an at-grade way that would carve the land deeper
        // than `TERRAIN_REFUSE` (or pile it that high) is not built: it
        // reshaped whole hillsides. A tunnel, a viaduct or a route along
        // the slope is asked for instead.
        let land = &self.landscape;
        if !land.is_flat() && kind != RoadKind::Path {
            let floor = crate::landscape::BANK_HEIGHT;
            let z = |i: usize| land.height(points[i]).max(floor) + lv(i);
            for i in 0..points.len().saturating_sub(1) {
                if lv(i) != 0.0 || lv(i + 1) != 0.0 {
                    continue;
                }
                let e = self.leg_earthwork(points[i], points[i + 1], z(i), z(i + 1), spec);
                if e.abs() >= TERRAIN_REFUSE {
                    return Some(format!(
                        "between points {} and {} the land {} {:.0} m: too much to {} at grade (at most {TERRAIN_REFUSE:.0} m); follow the slope, or raise or lower the road there ({})",
                        i + 1,
                        i + 2,
                        if e > 0.0 { "rises above it by" } else { "falls below it by" },
                        e.abs(),
                        if e > 0.0 { "cut" } else { "fill" },
                        if e > 0.0 { "a tunnel" } else { "a viaduct or a bridge" },
                    ));
                }
            }
        }
        for i in 0..points.len().saturating_sub(1) {
            let (a, b) = (points[i], points[i + 1]);
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let (p0, p1) = self.roads.segment_points(sid);
                // Closed: the track's height samples are vertices, and a
                // crossing exactly at one is still a crossing.
                let Some((t, u)) = crate::roads::segment_intersection_closed(a, b, p0, p1, 1e-3) else { continue };
                let s = self.roads.segment(sid);
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                if let Some(why) = rail_crossing_refusal(kind, s.kind, highway, mine, s.is_highway(), self.roads.segment_level(sid, u)) {
                    return Some(why);
                }
            }
        }
        // [r34-wild] Only park roads and trails cross a National Park.
        if let Some(why) = self.national_park_road_refusal(points, levels, spec) {
            return Some(why);
        }
        self.crossing_refusal(points, levels, spec, &[])
    }

    /// [r1-roads] (K1, K12) Why a way drawn along `points` at `levels`
    /// cannot cross the ways already built, if it cannot: where it crosses
    /// one at a height that is neither a junction nor clear of it. A way
    /// drawn a few metres off the other's level (a path raised 2 m over a
    /// path or a street) used to meet it at a junction at its own level,
    /// so the junction node lifted the way under it up to the deck (or
    /// dragged a deck down to the street); and a raised way over the
    /// highway (which meets nothing) stood at its drawn height, its deck
    /// through the lorries. Both need `GRADE_SEPARATION` of headroom, or
    /// the same level to meet. Crossings at the way's own ends are where
    /// it lands (it comes up or down to what it is dropped on) and are not
    /// counted, nor ways the railway refusal covers. `replaced`: polylines
    /// of roads being replaced (the Edit tool's road as it was), whose
    /// pieces are left out.
    pub fn crossing_refusal(&self, points: &[Vec2], levels: &[f32], spec: crate::roads::WaySpec, replaced: &[Vec<Vec2>]) -> Option<String> {
        let kind = spec.kind;
        if points.len() < 2 {
            return None;
        }
        let lv = |i: usize| levels.get(i).copied().filter(|l| l.is_finite()).unwrap_or(0.0);
        let class = spec.laying().class();
        let (first, last) = (points[0], points[points.len() - 1]);
        let is_replaced = |sid: SegmentId| {
            let (p0, p1) = self.roads.segment_points(sid);
            replaced.iter().any(|r| crate::geom::distance_to_polyline(p0, r) < 1.0 && crate::geom::distance_to_polyline(p1, r) < 1.0)
        };
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            // (K1) A node the way passes within snapping distance of is
            // joined too (`add_segment_between`): one of a shallow tunnel's
            // portal ramp, 4 m down, was pulled up to the path drawn over it.
            if kind != RoadKind::Rail && a.distance(b) > crate::roads::SNAP_RADIUS * 2.0 {
                let pad = Vec2::splat(crate::roads::SNAP_RADIUS);
                for sid in self.roads.segments_in_box(a.min(b) - pad, a.max(b) + pad) {
                    for n in [self.roads.segment(sid).a, self.roads.segment(sid).b] {
                        let node = self.roads.node(n);
                        let (t, q) = crate::geom::project_on_segment(node.pos, a, b);
                        let reach = crate::roads::END_SNAP_RADIUS + 2.0;
                        // Right on the line it is a crossing (said below).
                        if q.distance(node.pos) > crate::roads::SNAP_RADIUS || q.distance(node.pos) < 0.5 || q.distance(first) < reach || q.distance(last) < reach || is_replaced(sid) || self.roads.segment(sid).is_rail() {
                            continue;
                        }
                        let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                        let gap = mine - node.level;
                        let meets = node.segments.iter().filter_map(|&o| self.roads.try_segment(o)).any(|o| !crate::roads::separated(class, mine, o.class(), node.level));
                        if meets && gap.abs() >= CROSSING_LEVEL_SLACK && (mine != 0.0 || node.level != 0.0) {
                            let name = self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| if self.roads.segment(sid).kind == RoadKind::Path { "a path".to_string() } else { "a road".to_string() });
                            return Some(format!(
                                "it passes {:.1} m {} a junction of {name} at ({:.0}, {:.0}) close beside it: too close to pass {} it, too far off to meet it there. Keep {:.0} m or more off that point, take it {:.1} m further {}, or bring it to {name}'s level to join it",
                                gap.abs(),
                                if gap >= 0.0 { "above" } else { "below" },
                                node.pos.x,
                                node.pos.y,
                                if gap >= 0.0 { "over" } else { "under" },
                                crate::roads::SNAP_RADIUS,
                                UNDERPASS_CLEARANCE - gap.abs(),
                                if gap >= 0.0 { "up" } else { "down" },
                            ));
                        }
                    }
                }
            }
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let s = self.roads.segment(sid);
                if s.is_rail() || kind == RoadKind::Rail {
                    continue;
                }
                let (p0, p1) = self.roads.segment_points(sid);
                let Some((t, u)) = crate::roads::segment_intersection_closed(a, b, p0, p1, 1e-3) else { continue };
                let at = a.lerp(b, t);
                let reach = crate::roads::END_SNAP_RADIUS + s.half_width();
                if at.distance(first) < reach || at.distance(last) < reach || is_replaced(sid) {
                    continue;
                }
                let mine = lv(i) + (lv(i + 1) - lv(i)) * t;
                let theirs = self.roads.segment_level(sid, u);
                let gap = mine - theirs;
                let name = self.streets.of(sid).map(|st| st.name.clone()).unwrap_or_else(|| if s.kind == RoadKind::Path { "a path".to_string() } else { "a road".to_string() });
                let (way, raise, pass) = if gap >= 0.0 { ("above", true, "over") } else { ("below", false, "under") };
                if !crate::roads::separated(class, mine, s.class(), theirs) {
                    // They would meet: only at about the same level.
                    if gap.abs() >= CROSSING_LEVEL_SLACK && (mine != 0.0 || theirs != 0.0) {
                        return Some(format!(
                            "it crosses {name} {:.1} m {way} it at ({:.0}, {:.0}): too close to pass {pass} it, too far off to meet it at a junction. {} it {:.1} m more there (ways need {:.2} m between them to pass: the deck and {:.0} m of headroom), or bring it to {name}'s level to join it",
                            gap.abs(),
                            at.x,
                            at.y,
                            if raise { "Raise" } else { "Lower" },
                            UNDERPASS_CLEARANCE - gap.abs(),
                            UNDERPASS_CLEARANCE,
                            crate::landscape::HEADROOM,
                        ));
                    }
                    continue;
                }
                // They pass one over the other: the upper one must clear the
                // lower, unless it is at grade (then the sim lifts it).
                // Over a way standing on a fill or lifted over another (the
                // highway's embankment), by how high it really stands.
                let clear = if raise && self.relief && !self.road_z.is_empty() {
                    let natural = self.landscape.height(at).max(if self.landscape.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT });
                    mine - (self.road_height(sid, u) - natural).max(theirs)
                } else {
                    gap.abs()
                };
                let upper_fixed = if raise { mine != 0.0 } else { theirs != 0.0 };
                if upper_fixed && clear < UNDERPASS_CLEARANCE - 0.01 {
                    let gap = clear.max(0.0);
                    return Some(format!(
                        "it passes only {:.1} m {way} {name} at ({:.0}, {:.0}), which it cannot meet: {} it {:.1} m more there to clear it ({UNDERPASS_CLEARANCE:.2} m: the deck and {:.0} m of headroom)",
                        gap.abs(),
                        at.x,
                        at.y,
                        if raise { "raise" } else { "lower" },
                        UNDERPASS_CLEARANCE - gap.abs(),
                        crate::landscape::HEADROOM,
                    ));
                }
            }
        }
        None
    }
}

/// A way of `mine` kind at level `mine_level` meeting one of `theirs` kind
/// at `their_level`, where one of them is the railway: refused (with the
/// reason) unless they pass one over the other or meet at grade, within a
/// metre. A level crossing has to be level: the track cannot follow a road
/// down a portal ramp or up to a deck.
fn rail_crossing_refusal(mine: RoadKind, theirs: RoadKind, highway: bool, mine_level: f32, their_highway: bool, their_level: f32) -> Option<String> {
    if (mine == RoadKind::Rail) == (theirs == RoadKind::Rail) {
        return None;
    }
    let gap = mine_level - their_level;
    if crate::roads::grade_separated(highway, mine_level, their_highway, their_level) || gap.abs() < 1.0 {
        return None;
    }
    // [sc-street] Enough to clear it, not just to stop meeting it.
    let need = UNDERPASS_CLEARANCE - gap.abs();
    let (what, other) = if mine == RoadKind::Rail { ("the track", "the road") } else { ("the road", "the railway") };
    let (way, verb) = if gap < 0.0 { ("below", "lower") } else { ("above", "raise") };
    Some(format!(
        "{what} meets {other} {:.1} m {way} it: a level crossing must be at grade. {} {what} {need:.1} m more there to pass {} it, or start the ramp past the crossing",
        gap.abs(),
        if verb == "lower" { "Lower" } else { "Raise" },
        if gap < 0.0 { "under" } else { "over" }
    ))
}

/// [pt-visual] Metres of cut or fill on an at-grade leg (`leg_earthwork`)
/// from which the Road tool says the land does not suit it.
pub const TERRAIN_FIT_WARN: f32 = 6.0;

/// [pt-visual] Metres of cut or fill on an at-grade leg from which the
/// Road tool refuses it (`road_refusal`).
pub const TERRAIN_REFUSE: f32 = 15.0;

/// [r1-roads] Metres two ways may differ in level where they cross and
/// still meet at a junction (`crossing_refusal`): the junction is laid at
/// one level, so a way drawn further off it would be bent to meet it.
pub const CROSSING_LEVEL_SLACK: f32 = 1.0;

/// [pt-visual] Degrees a highway or railway may turn at one drawn point
/// before the Road tool calls it a sharp corner.
pub const SHARP_TURN_WARN: f32 = 35.0;
