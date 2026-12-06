//! The landscape's hooks into the world: road heights and bridges, lots on
//! water or steep ground, the built ground, the highway and its through
//! traffic, and the docks with their ships.

use super::*;
use crate::landscape::{BRIDGE_CLEARANCE, HIGHWAY_HALF_GAP, HIGHWAY_LANES, HIGHWAY_Y, UNDERPASS_CLEARANCE, WATER_LEVEL};
use crate::ports::{self, Port, PortId, PortKind, Ship, ShipKind};
use crate::zoning::WaterMask;

mod heights;
/// [r19-hills] The earthwork limits, for the hill route search.
pub(crate) use heights::{BENCH_EARTHWORK, TERRAIN_FIT_WARN, TERRAIN_REFUSE};
mod bridges;
mod highway;
mod dock_access;
mod docks;
mod ships;
pub mod hulls;
#[cfg(test)]
mod tests;

/// Price of a metre of new bridge deck.
pub const BRIDGE_COST_PER_M: f32 = 60.0;
/// Steepest grade a highway, a slip road, a roundabout or a ramp onto a
/// deck or down to a cutting keeps; rail and paths have their own, and
/// [r4-hillside] town streets laid on the land follow it steeper
/// ([`LOCAL_STREET_GRADE`], [`AVENUE_GRADE`]).
pub const STREET_GRADE: f32 = 0.07;
/// [r4-hillside] Steepest a local street (up to three lanes, not a
/// highway) climbs on the land: San Francisco's steepest blocks run 30%,
/// Hong Kong's Mid-Levels lanes as much. It was 7% for every street, so a
/// street up a hillside was eased onto cuttings and embankments that
/// carved the hill. Cars and buses slow on the climb
/// (`traffic::climb_factor`).
pub const LOCAL_STREET_GRADE: f32 = 0.25;
/// [r4-hillside] Steepest an avenue (four lanes or more, two each way)
/// climbs on the land.
pub const AVENUE_GRADE: f32 = 0.11;
pub const RAIL_GRADE: f32 = 0.03;
/// [pt-walk] A path may climb as steeply as a flight of stairs (drawn as
/// steps past `nd_procgen::street::STAIRS_FROM`): it follows the land down
/// a hillside, or zig-zags, instead of being eased onto a ramp that leaves
/// it standing on an embankment in the air.
pub const PATH_GRADE: f32 = 0.6;
/// At most this many through cars on the highway at once.
pub const MAX_THROUGH_CARS: usize = 100;
/// Chance per tick that a through car joins each carriageway.
pub const THROUGH_CHANCE: f64 = 0.45;
/// How far a bridge deck reaches onto each bank.
const ABUTMENT: f32 = 5.0;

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

/// Spacing of the inner height samples along a long street or path.
pub const INNER_STEP: f32 = 30.0;
/// [r1-roads] (K5) The same along a footpath: closely, so a path up a
/// hillside lies on the slope. Sampled every 30 m it ran in straight
/// chords, cut metres into every crest (the hill graded down to it) and
/// standing over every hollow.
pub const PATH_INNER_STEP: f32 = 6.0;

/// Heights inside long streets and paths, between their nodes, so a street
/// drawn as one long leg over a hill follows the land instead of running
/// dead straight from end to end (and the ground under it is not cut and
/// filled by metres to that straight line).
///
/// A street's vertices decide where its parcels are cut (parcel keys are
/// their centres and frontages), so the samples cannot be new road nodes as
/// the highway's and the track's are (`sample_heights`): they are kept per
/// segment as `(t, z)` in rising `t`, every `INNER_STEP` or so, and read
/// through [`crate::landscape::way_height`] by everything that sets things
/// on a way (cars, lots, the built ground, the street mesh). Nothing about
/// the network or the parcels changes.
///
/// Each sample takes the land's height there, held within the way's grade
/// of both ends and of its neighbours (forward and back passes). Ways off
/// the ground (decks, tunnels, cuttings, any level the player set), the
/// highway and track (which have real vertices), and ways in a grade
/// crossing (whose underpass is worked out on the straight line) keep the
/// straight line, as does the flat map. An empty list is the straight line.
fn inner_heights(land: &crate::landscape::Landscape, roads: &crate::roads::RoadNetwork, z: &[f32], floor: f32, crossings: &[crate::roads::Crossing]) -> Vec<Vec<(f32, f32)>> {
    let mut out = vec![Vec::new(); roads.segments.len()];
    if land.is_flat() {
        return out;
    }
    let crossed: std::collections::BTreeSet<u32> = crossings.iter().flat_map(|c| [c.upper.0 .0, c.lower.0 .0]).collect();
    // [r24-tiles] Out to the land bought, as the nodes' heights are
    // (`rebuild_ground`): a street on a bought tile took its inner heights
    // from the start map's edge.
    let edge = land.land_half();
    for (sid, s) in roads.alive_segments() {
        if s.bridge || s.viaduct || s.tunnel || s.is_rail() || s.is_highway() || s.ring || crossed.contains(&sid.0) {
            continue;
        }
        if roads.node(s.a).level != 0.0 || roads.node(s.b).level != 0.0 {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        let step = if s.kind == RoadKind::Path { PATH_INNER_STEP } else { INNER_STEP };
        if len < step * 1.5 {
            continue;
        }
        let (za, zb) = (z.get(s.a.0 as usize).copied().unwrap_or(0.0), z.get(s.b.0 as usize).copied().unwrap_or(0.0));
        // [r14-cliffs] A street left steeper than its grade between its
        // ends (`STREET_EARTHWORK_MAX`) follows the land between them; it
        // ran as a straight chord through every crest and hollow.
        // Where the land between them is steeper still (a flat foot, then
        // the hill), the street climbs as steeply as the land does there,
        // or it stood as a chord 20 m over the hollow.
        let m = (len / step).round().max(2.0) as usize;
        let ds = len / m as f32;
        let grade = segment_grade(roads, s);
        let chord = (zb - za).abs() / len;
        let g = if chord > grade {
            let at = |k: usize| land.height(a.lerp(b, k as f32 / m as f32).clamp(Vec2::splat(-edge), Vec2::splat(edge))).max(floor);
            let pitch = (0..m).map(|k| (at(k + 1) - at(k)).abs() / ds).fold(0.0f32, f32::max);
            chord.max(pitch) + 0.01
        } else {
            grade
        };
        let mut h: Vec<f32> = (1..m)
            .map(|k| {
                let (t, sk) = (k as f32 / m as f32, k as f32 * ds);
                let p = a.lerp(b, t).clamp(Vec2::splat(-edge), Vec2::splat(edge));
                let lo = (za - g * sk).max(zb - g * (len - sk));
                let hi = (za + g * sk).min(zb + g * (len - sk));
                if lo > hi { za + (zb - za) * t } else { land.height(p).max(floor).clamp(lo, hi) }
            })
            .collect();
        // Neighbour to neighbour within the grade, both ways.
        let mut prev = za;
        for v in h.iter_mut() {
            *v = v.clamp(prev - g * ds, prev + g * ds);
            prev = *v;
        }
        let mut next = zb;
        for v in h.iter_mut().rev() {
            *v = v.clamp(next - g * ds, next + g * ds);
            next = *v;
        }
        let samples: Vec<(f32, f32)> = h.into_iter().enumerate().map(|(k, v)| ((k + 1) as f32 / m as f32, v)).collect();
        if samples.iter().any(|&(t, v)| (v - (za + (zb - za) * t)).abs() > 0.05) {
            out[sid.0 as usize] = samples;
        }
    }
    out
}

/// Steepest grade a way of this kind keeps off the land: on a deck, down to
/// a cutting or a tunnel, a ramp between levels.
pub fn way_grade(kind: RoadKind) -> f32 {
    match kind {
        RoadKind::Rail => RAIL_GRADE,
        RoadKind::Path => PATH_GRADE,
        RoadKind::Street => STREET_GRADE,
    }
}

/// [r4-hillside] Steepest grade a way of this kind and lanes climbs on the
/// land: a local street [`LOCAL_STREET_GRADE`], an avenue
/// [`AVENUE_GRADE`], a highway [`STREET_GRADE`] as before (a built slip
/// road too, `segment_grade`), rail and paths their own.
pub fn land_grade(kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> f32 {
    match kind {
        RoadKind::Street if crate::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, None).laying().highway => STREET_GRADE,
        RoadKind::Street if lanes_fwd + lanes_bwd >= 4 || (lanes_fwd >= 2 && lanes_bwd >= 2) => AVENUE_GRADE,
        RoadKind::Street => LOCAL_STREET_GRADE,
        _ => way_grade(kind),
    }
}

/// [r4-hillside] What the grade limit of [`land_grade`] is called, for the
/// Road tool's warnings.
pub fn land_grade_label(kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> &'static str {
    match kind {
        RoadKind::Rail => "a railway",
        RoadKind::Path => "a path's stairs",
        RoadKind::Street if crate::roads::WaySpec::new(kind, lanes_fwd, lanes_bwd, None).laying().highway => "a highway",
        RoadKind::Street if land_grade(kind, lanes_fwd, lanes_bwd) == AVENUE_GRADE => "an avenue",
        RoadKind::Street => "a local street",
    }
}

/// [r4-hillside] The grade the built segment `s` keeps: the land grade of
/// its kind (`land_grade`) on the land, its kind's structure grade
/// (`way_grade`) where it is off the land (a deck, a tunnel, an end the
/// player raised or sank, a roundabout's ring, a motorway).
pub fn segment_grade(roads: &crate::roads::RoadNetwork, s: &crate::roads::Segment) -> f32 {
    // [r14-cliffs] A ring road (`RoadNetwork::is_ring_road`) climbs the land
    // as any street; a compact roundabout keeps the structure grade.
    let structure = s.bridge || s.viaduct || s.tunnel || roads.is_compact_ring(s) || s.is_motorway() || roads.node(s.a).level != 0.0 || roads.node(s.b).level != 0.0;
    if structure {
        way_grade(s.kind)
    } else if s.ring {
        // A one-way ring of three lanes is no highway: an avenue's grade.
        if s.lanes_fwd >= 3 { AVENUE_GRADE } else { LOCAL_STREET_GRADE }
    } else {
        land_grade(s.kind, s.lanes_fwd, s.lanes_bwd)
    }
}

/// [r14-cliffs] Deepest a town street or path laid on the land is cut into
/// it, or stands on a fill above it, at a node, m. The heights used to be
/// eased with no limit: wherever a street ran up ground steeper than its
/// grade, its high end was lowered to its low end's height plus the grade,
/// and that carried on from node to node up the hill, so a whole district
/// on a hillside (Neon Market, Harvey's day-81 city) was dug 50-63 m into
/// it from the junction at its foot. Past this a street climbs steeper
/// than its grade instead (cars slow on the climb, `traffic::climb_factor`;
/// the Road tool warns and offers a switchback when it is laid), and the
/// street, its lots and the ground beside it stay with the land.
pub const STREET_EARTHWORK_MAX: f32 = 6.0;

/// [r14-cliffs] The band a node's height is eased within: `land` ±
/// `STREET_EARTHWORK_MAX` when every live way at it is a town street or a
/// path on the land (a roundabout's ring too; no deck, tunnel, ramp,
/// motorway or railway, and
/// no end the player raised or sank), else unbounded: structures keep
/// their grades and are held by walls or piers where they leave the land.
pub(in crate::world) fn node_earthwork_band(roads: &crate::roads::RoadNetwork, node: usize, land: f32) -> (f32, f32) {
    let free = (f32::NEG_INFINITY, f32::INFINITY);
    let Some(nd) = roads.nodes.get(node) else { return free };
    if nd.level != 0.0 {
        return free;
    }
    let mut any = false;
    for &sid in &nd.segments {
        let s = roads.segment(sid);
        if !s.alive {
            continue;
        }
        any = true;
        let structure = s.bridge || s.viaduct || s.tunnel || s.ramp || s.is_motorway() || s.is_rail() || roads.node(s.a).level != 0.0 || roads.node(s.b).level != 0.0;
        if structure || (crate::roads::WaySpec { car_only: None, ..s.spec() }).laying().highway {
            return free;
        }
    }
    if !any {
        return free;
    }
    (land - STREET_EARTHWORK_MAX, land + STREET_EARTHWORK_MAX)
}

/// Ease node heights `z` to the grades of `segs` (a, b, length, grade):
/// first every free node is brought down to within its grade of a fixed
/// node below it (the approach to a cutting), then the high end of anything
/// too steep is lowered (a cutting), never below its `least` (a bridge end
/// keeps its deck), so a way climbing to the hills at the map edge cuts
/// into them rather than carrying the basin up on an embankment as high as
/// the hills; last the low end of anything still too steep is raised (fill
/// and embankment, the approaches to a deck). Fixed nodes never move.
/// [r14-cliffs] No node leaves its `band` (`node_earthwork_band`): a town street
/// is lowered at most `STREET_EARTHWORK_MAX` into the land and raised at
/// most as far above it; past that the way stays steeper than its grade.
fn ease_heights(z: &mut [f32], fixed: &[bool], least: &[f32], segs: &[(usize, usize, f32, f32)], band: &[(f32, f32)]) {
    let n = z.len();
    let lo = |k: usize| least[k].max(band.get(k).map_or(f32::NEG_INFINITY, |b| b.0));
    let hi = |k: usize| band.get(k).map_or(f32::INFINITY, |b| b.1);
    if fixed.iter().any(|f| *f) {
        let mut cap: Vec<f32> = (0..n).map(|k| if fixed[k] { z[k] } else { f32::INFINITY }).collect();
        for _ in 0..200 {
            let mut changed = false;
            for &(a, b, len, grade) in segs {
                let max = len * grade;
                if !fixed[b] && cap[a] + max < cap[b] - 1e-3 {
                    cap[b] = cap[a] + max;
                    changed = true;
                }
                if !fixed[a] && cap[b] + max < cap[a] - 1e-3 {
                    cap[a] = cap[b] + max;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for k in 0..n {
            if !fixed[k] {
                z[k] = z[k].min(cap[k].max(lo(k)));
            }
        }
    }
    for _ in 0..200 {
        let mut changed = false;
        for &(a, b, len, grade) in segs {
            let max = len * grade;
            if z[a] > z[b] + max + 1e-3 && !fixed[a] && z[a] > lo(a) + 1e-3 {
                z[a] = (z[b] + max).max(lo(a));
                changed = true;
            } else if z[b] > z[a] + max + 1e-3 && !fixed[b] && z[b] > lo(b) + 1e-3 {
                z[b] = (z[a] + max).max(lo(b));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for _ in 0..200 {
        let mut changed = false;
        for &(a, b, len, grade) in segs {
            let max = len * grade;
            if z[a] > z[b] + max + 1e-3 && !fixed[b] && z[b] < hi(b) - 1e-3 {
                z[b] = (z[a] - max).min(hi(b));
                changed = true;
            } else if z[b] > z[a] + max + 1e-3 && !fixed[a] && z[a] < hi(a) - 1e-3 {
                z[a] = (z[b] - max).min(hi(a));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}
