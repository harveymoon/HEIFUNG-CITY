//! [r18-bikes] Paths over highways and path tunnels with portals: what the
//! Road tool lays when a footpath is drawn across a highway, and the
//! levels the Tunnel button gives a path.
//!
//! Harvey's flag 1 (2026-11-25): a path drawn at grade to take cyclists
//! over the highway was laid at grade, and where it crossed the
//! carriageways the highway (ranked above it) was lifted over it on a
//! short deck, so the path ran down in a walled cut beside the raised
//! highway: "it looks like it's underground". A footpath drawn at grade
//! across a highway now goes over it on a footbridge deck with a ramp at
//! each side ([`World::path_over_highways`]), as streets get the
//! Street-over interchange. Flag 2: the Tunnel button set every point of
//! the path 8 m down, its far end too, so it ended in the earth with no
//! way out and nobody used it; a path tunnel now keeps its ends at grade
//! with a ramp down to the bore at each ([`tunnel_with_portals`]).

use super::*;
use crate::roads::{GRADE_SEPARATION, TUNNEL_DEPTH};

/// The grade a path's ramp up to a bridge over the highway is laid at:
/// rideable, if stiff. Steeper (to `PATH_GRADE`, a stair) only where there
/// is no room.
pub const BRIDGE_RAMP_GRADE: f32 = 0.2;
/// The grade of a path tunnel's portal ramps.
pub const PORTAL_GRADE: f32 = 0.25;
/// Height of the path's deck over the highway's carriageway, metres (the
/// underpass clearance and a little more). [sc-street] With the clearance
/// at 6.45 m this leaves 5.8 m under the path's 1.2 m deck: the UK's
/// footbridge headroom is 5.7 m (DMRB CD 127, 0.6 m over a road bridge's,
/// as a footbridge is light to strike).
const OVER_CLEARANCE: f32 = crate::landscape::UNDERPASS_CLEARANCE + 0.6;
/// The deck runs this far past each carriageway's edge, metres.
const DECK_MARGIN: f32 = 2.0;
/// Carriageways closer than this along the path share one bridge, metres.
const ONE_BRIDGE: f32 = 40.0;

/// A path over the highway: its points and levels, the deck's height above
/// the ground, and how many carriageways it spans.
#[derive(Clone, Debug, PartialEq)]
pub struct PathOver {
    pub points: Vec<Vec2>,
    pub levels: Vec<f32>,
    pub deck: f32,
    pub spans: usize,
}

/// One bridge: from `lo` to `hi` metres along the path, `deck` metres up.
#[derive(Clone, Copy, Debug)]
struct Span {
    lo: f32,
    hi: f32,
    deck: f32,
    carriageways: usize,
}

/// Arc length at each point of a polyline.
fn arcs(points: &[Vec2]) -> Vec<f32> {
    let mut arc = vec![0.0f32; points.len()];
    for i in 1..points.len() {
        arc[i] = arc[i - 1] + points[i - 1].distance(points[i]);
    }
    arc
}

/// The point `s` metres along a polyline (with its arc lengths).
fn point_at(points: &[Vec2], arc: &[f32], s: f32) -> Vec2 {
    for i in 1..points.len() {
        if s <= arc[i] {
            let len = arc[i] - arc[i - 1];
            return if len > 1e-6 { points[i - 1].lerp(points[i], (s - arc[i - 1]) / len) } else { points[i] };
        }
    }
    *points.last().unwrap_or(&Vec2::ZERO)
}

/// `points` with points added at the arc positions `at` (each with the
/// level `level_at` gives there), and every point's level from it.
fn with_levels(points: &[Vec2], at: &[f32], level_at: impl Fn(f32) -> f32) -> (Vec<Vec2>, Vec<f32>) {
    let arc = arcs(points);
    let total = *arc.last().unwrap_or(&0.0);
    let mut marks: Vec<(f32, Vec2)> = points.iter().zip(&arc).map(|(p, s)| (*s, *p)).collect();
    for &s in at {
        if s > 0.5 && s < total - 0.5 && !marks.iter().any(|m| (m.0 - s).abs() < 0.5) {
            marks.push((s, point_at(points, &arc, s)));
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let levels = marks.iter().map(|m| (level_at(m.0) * 10.0).round() / 10.0).collect();
    (marks.into_iter().map(|m| m.1).collect(), levels)
}

/// [r18-bikes] (flag 2) A path tunnel with its ends at grade and a ramp
/// down to the bore at each: the points (portal points added where the
/// ramps reach the bore) and their levels. A tunnel too short for both
/// ramps dips as deep as they meet.
pub fn tunnel_with_portals(points: &[Vec2]) -> (Vec<Vec2>, Vec<f32>) {
    tunnel_with_portals_keeping(points, &[], [true, true])
}

/// [RA2] As [`tunnel_with_portals`], but only the `free` ends (start, end)
/// come up to grade: an end that snapped onto another road keeps the level
/// it was given (a tunnel continuing a tunnel joins it at its depth), and
/// the bore runs at the deepest level given, `TUNNEL_DEPTH` at least
/// (`elevation: -16` to pass under the metro stays -16). Missing levels
/// count as `TUNNEL_DEPTH`.
pub fn tunnel_with_portals_keeping(points: &[Vec2], levels: &[f32], free: [bool; 2]) -> (Vec<Vec2>, Vec<f32>) {
    if points.len() < 2 {
        return (points.to_vec(), vec![0.0; points.len()]);
    }
    let total = *arcs(points).last().unwrap_or(&0.0);
    let level = |i: usize| levels.get(i).copied().unwrap_or(TUNNEL_DEPTH);
    let depth = (0..points.len()).map(level).fold(TUNNEL_DEPTH, f32::min);
    let start = if free[0] { 0.0 } else { level(0) };
    let end = if free[1] { 0.0 } else { level(points.len() - 1) };
    let (r0, r1) = ((start - depth).abs() / PORTAL_GRADE, (end - depth).abs() / PORTAL_GRADE);
    // Each end's ramp to the bore; where they overlap (a short tunnel) the
    // shallower holds, so it dips only as deep as they meet.
    let level_at = move |s: f32| -> f32 {
        let ramp = |from: f32, r: f32, d: f32| if r <= 1e-6 { depth } else { from + (depth - from) * (d.max(0.0) / r).min(1.0) };
        ramp(start, r0, s).max(ramp(end, r1, total - s))
    };
    let mut at = Vec::new();
    if r0 > 1e-6 {
        at.push(r0);
    }
    if r1 > 1e-6 {
        at.push(total - r1);
    }
    with_levels(points, &at, level_at)
}

impl World {
    /// [r18-bikes] (flag 1) A footpath drawn at grade (`levels` all 0)
    /// across one or more highway carriageways near grade: the same path
    /// lifted over them on a deck, `OVER_CLEARANCE` above the highway as
    /// it stands there (on its embankment, if any), with a ramp up to it
    /// and down again at `BRIDGE_RAMP_GRADE` (steeper, to `PATH_GRADE`,
    /// where the room runs out). `Ok(None)` when it crosses no highway or
    /// is not at grade; `Err` (why) when there is not room to climb that
    /// high before the highway.
    pub fn path_over_highways(&self, points: &[Vec2], levels: &[f32]) -> Result<Option<PathOver>, String> {
        if points.len() < 2 || levels.iter().any(|l| *l != 0.0) {
            return Ok(None);
        }
        let arc = arcs(points);
        let total = *arc.last().unwrap_or(&0.0);
        let (first, last) = (points[0], points[points.len() - 1]);
        let floor = if self.landscape.is_flat() { 0.0 } else { crate::landscape::BANK_HEIGHT };
        let mut spans: Vec<Span> = Vec::new();
        for i in 0..points.len() - 1 {
            let (a, b) = (points[i], points[i + 1]);
            let len = a.distance(b);
            for sid in self.roads.segments_in_box(a.min(b), a.max(b)) {
                let s = self.roads.segment(sid);
                if !s.alive || !s.is_highway() || s.tunnel {
                    continue;
                }
                let (p0, p1) = self.roads.segment_points(sid);
                let Some((t, u)) = crate::geom::segment_intersection_closed(a, b, p0, p1, 1e-3) else { continue };
                let at = a.lerp(b, t);
                let theirs = self.roads.segment_level(sid, u);
                // Already high above (a viaduct) or deep below: the path
                // passes under or over it as it is.
                if theirs.abs() >= GRADE_SEPARATION {
                    continue;
                }
                let reach = crate::roads::END_SNAP_RADIUS + s.half_width();
                if at.distance(first) < reach || at.distance(last) < reach {
                    continue;
                }
                let natural = self.landscape.height(at).max(floor);
                let stands = if self.relief && !self.road_z.is_empty() { (self.road_height(sid, u) - natural).max(theirs) } else { theirs.max(0.0) };
                let deck = stands + OVER_CLEARANCE;
                let s_at = arc[i] + t * len;
                // Across the carriageway at the angle the path meets it.
                let d = (b - a).normalize_or_zero();
                let sd = (p1 - p0).normalize_or_zero();
                let sin = d.perp_dot(sd).abs().max(0.3);
                let half = s.half_width() / sin + DECK_MARGIN;
                // One carriageway met once (where two of its pieces meet
                // over the path, both find it).
                if spans.iter().any(|x| ((x.lo + x.hi) * 0.5 - s_at).abs() < 1.0) {
                    continue;
                }
                spans.push(Span { lo: s_at - half, hi: s_at + half, deck, carriageways: 1 });
            }
        }
        if spans.is_empty() {
            return Ok(None);
        }
        spans.sort_by(|x, y| x.lo.total_cmp(&y.lo));
        let mut merged: Vec<Span> = Vec::new();
        for sp in spans {
            match merged.last_mut() {
                Some(m) if sp.lo - m.hi < ONE_BRIDGE => {
                    m.hi = m.hi.max(sp.hi);
                    m.deck = m.deck.max(sp.deck);
                    m.carriageways += 1;
                }
                _ => merged.push(sp),
            }
        }
        // The ramps: gentle where there is room, steeper where not, and
        // refused where even a stair's grade will not reach the deck.
        let mut ramps: Vec<(f32, f32)> = Vec::new();
        for (k, m) in merged.iter().enumerate() {
            let room_before = m.lo - if k == 0 { 0.0 } else { merged[k - 1].hi + ramps[k - 1].1 };
            let room_after = if k + 1 < merged.len() { (merged[k + 1].lo - m.hi) * 0.5 } else { total - m.hi };
            let gentle = m.deck / BRIDGE_RAMP_GRADE;
            let steepest = m.deck / crate::world::water::PATH_GRADE;
            let (rb, ra) = (gentle.min(room_before), gentle.min(room_after));
            if rb < steepest || ra < steepest {
                let (side, room) = if rb < steepest { ("before", room_before) } else { ("after", room_after) };
                return Err(format!(
                    "a path over the highway here climbs {:.1} m to clear it and needs at least {:.0} m of ramp {side} it ({:.0} m at a gentle {:.0}%), but has {:.0} m: start the path further back, or draw it at the Tunnel level to go under",
                    m.deck,
                    steepest,
                    gentle,
                    BRIDGE_RAMP_GRADE * 100.0,
                    room.max(0.0)
                ));
            }
            ramps.push((rb, ra));
        }
        let level_at = |s: f32| -> f32 {
            let mut best = 0.0f32;
            for (m, &(rb, ra)) in merged.iter().zip(&ramps) {
                let l = if s < m.lo - rb || s > m.hi + ra {
                    0.0
                } else if s < m.lo {
                    m.deck * (s - (m.lo - rb)) / rb.max(1e-3)
                } else if s > m.hi {
                    m.deck * ((m.hi + ra) - s) / ra.max(1e-3)
                } else {
                    m.deck
                };
                best = best.max(l);
            }
            best
        };
        let mut marks = Vec::new();
        for (m, &(rb, ra)) in merged.iter().zip(&ramps) {
            marks.extend_from_slice(&[m.lo - rb, m.lo, m.hi, m.hi + ra]);
        }
        let (pts, lv) = with_levels(points, &marks, level_at);
        Ok(Some(PathOver { points: pts, levels: lv, deck: merged.iter().map(|m| m.deck).fold(0.0, f32::max), spans: merged.iter().map(|m| m.carriageways).sum() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_tunnel_keeps_its_ends_at_grade_with_ramps_down() {
        let (pts, lv) = tunnel_with_portals(&[Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0)]);
        assert_eq!(lv.first(), Some(&0.0));
        assert_eq!(lv.last(), Some(&0.0));
        assert_eq!(pts.len(), 4, "a portal point each side: {pts:?}");
        assert!(lv[1..3].iter().all(|l| (*l - TUNNEL_DEPTH).abs() < 0.01), "{lv:?}");
        let ramp = pts[1].x;
        assert!((ramp - (-TUNNEL_DEPTH) / PORTAL_GRADE).abs() < 0.01, "{ramp}");
        // Too short for both ramps: dips only as deep as they meet.
        let (_, lv) = tunnel_with_portals(&[Vec2::new(0.0, 0.0), Vec2::new(40.0, 0.0)]);
        assert!(lv.iter().all(|l| *l > TUNNEL_DEPTH && *l <= 0.0), "{lv:?}");
    }

    #[test]
    fn a_path_tunnel_joining_a_tunnel_keeps_that_end_down() {
        // [RA2] The end snapped onto another tunnel stays at its level; the
        // free end comes up on a ramp; a deeper bore given stays deep.
        let line = [Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0)];
        let (pts, lv) = tunnel_with_portals_keeping(&line, &[TUNNEL_DEPTH, TUNNEL_DEPTH], [true, false]);
        assert_eq!(lv.first(), Some(&0.0), "{lv:?}");
        assert_eq!(lv.last(), Some(&TUNNEL_DEPTH), "joins the tunnel at its depth: {lv:?}");
        assert_eq!(pts.len(), 3, "one portal point: {pts:?}");
        let (_, lv) = tunnel_with_portals_keeping(&line, &[-16.0, -16.0], [true, true]);
        assert!(lv.iter().any(|l| (*l + 16.0).abs() < 0.01), "the bore stays 16 m down: {lv:?}");
        assert_eq!((lv.first(), lv.last()), (Some(&0.0), Some(&0.0)));
        // Both ends free: the same as before.
        assert_eq!(tunnel_with_portals_keeping(&line, &[-6.0, -6.0], [true, true]), tunnel_with_portals(&line));
    }

    fn highway_town() -> World {
        let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
        // A three-lane carriageway each way, 20 m apart, east-west.
        w.add_road(&[Vec2::new(-400.0, 10.0), Vec2::new(400.0, 10.0)], 3, 0);
        w.add_road(&[Vec2::new(400.0, -10.0), Vec2::new(-400.0, -10.0)], 3, 0);
        w
    }

    #[test]
    fn a_path_drawn_at_grade_across_the_highway_goes_over_it() {
        let w = highway_town();
        let pts = [Vec2::new(0.0, -120.0), Vec2::new(0.0, 120.0)];
        let over = w.path_over_highways(&pts, &[0.0, 0.0]).expect("room to climb").expect("it crosses the highway");
        assert_eq!(over.spans, 2, "both carriageways, one bridge");
        assert!(over.deck >= crate::landscape::UNDERPASS_CLEARANCE, "clears the lorries: {}", over.deck);
        assert_eq!(over.levels.first(), Some(&0.0));
        assert_eq!(over.levels.last(), Some(&0.0));
        // Over each carriageway the path is at the deck.
        for y in [-10.0f32, 10.0] {
            let k = (1..over.points.len()).find(|&k| over.points[k].y >= y).unwrap();
            let (a, b) = (over.points[k - 1], over.points[k]);
            let t = (y - a.y) / (b.y - a.y);
            let l = over.levels[k - 1] + (over.levels[k] - over.levels[k - 1]) * t;
            assert!((l - over.deck).abs() < 0.2, "at y {y}: level {l}, deck {}", over.deck);
        }
        // What it lays is not refused.
        assert_eq!(w.road_refusal(&over.points, &over.levels, crate::roads::WaySpec::new(RoadKind::Path, 0, 0, None)), None);
        // Drawn at a level of its own (a tunnel), it is left as drawn.
        assert_eq!(w.path_over_highways(&pts, &[-8.0, -8.0]), Ok(None));
        // Too short to climb before the highway: said why.
        let short = [Vec2::new(0.0, -26.0), Vec2::new(0.0, 120.0)];
        assert!(w.path_over_highways(&short, &[0.0, 0.0]).is_err());
    }
}
