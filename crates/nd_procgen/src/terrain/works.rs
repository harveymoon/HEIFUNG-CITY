//! Works on and over the ground and the water: viaducts and their
//! pillars, underpasses, tunnel portals, abutments, bridges, piers, dams,
//! tidal caissons and the hot spots' vents.

use super::parapets::{Floors, Run, Stands};
use super::*;
use crate::buildings::parts::rock_world;

/// A deck's section: slab depth, and the rail and parapet wall along each
/// edge (heights over the deck's datum).
#[derive(Clone, Copy)]
pub(crate) struct Deck {
    pub(crate) thick: f32,
    /// How far in from the edge both stand.
    rail_in: f32,
    rail_y: f32,
    rail: f32,
    /// A parapet wall under the rail (a motorway's barrier stands in for it).
    walls: bool,
    wall_y: f32,
    wall_w: f32,
    wall_h: f32,
}

impl Deck {
    /// The same with its slab this much lower, its underside, its walls and its rails as before.
    const fn lower(self, by: f32) -> Deck {
        Deck { thick: self.thick - by, rail_y: self.rail_y + by, wall_y: self.wall_y + by, wall_h: self.wall_h + by, ..self }
    }
}

/// Decks over underpasses, `BRIDGE_DROP` under the height of the way they carry.
const BRIDGE_DECK: Deck = Deck { thick: 1.4, rail_in: 0.2, rail_y: 1.0, rail: 0.15, walls: true, wall_y: 0.45, wall_w: 0.35, wall_h: 0.5 };
const BRIDGE_DROP: f32 = 0.03;
/// So much lower yet under a street and its sidewalks: inside a bend that climbs the slab
/// came through the asphalt. (Not under a highway, whose barriers would stand in the air.)
const STREET_DROP: f32 = 0.1;
/// Viaducts (and the plan preview's raised roads).
pub(crate) const VIADUCT_DECK: Deck = Deck { thick: 1.2, rail_in: 0.2, rail_y: 1.05, rail: 0.12, walls: true, wall_y: 0.5, wall_w: 0.3, wall_h: 0.55 };

/// The concrete and the steel of all that is built under and over the ways.
pub(crate) fn deck_colors(palette: &Palette) -> [[f32; 3]; 2] {
    [mul(palette.concrete(0), 0.85), mul(palette.steel, 0.8)]
}

/// The posts under a parapet's rail stand about this far apart, meters.
const POSTS: f32 = 2.0;

/// The rail (and the parapet wall with the posts it stands on) along a deck's
/// edge from `a` to `b`, where it `stands`.
pub(crate) fn parapet(g: &mut Geometry, a: glam::Vec3, b: glam::Vec3, d: &Deck, stands: Stands, concrete: [f32; 3], steel: [f32; 3]) {
    use glam::Vec3;
    for (from, to) in stands(a, b) {
        let (p, q) = (a.lerp(b, from), a.lerp(b, to));
        let m = g.part(Surface::Matte);
        m.beam(p + Vec3::Y * d.rail_y, q + Vec3::Y * d.rail_y, d.rail, rgba(steel));
        if d.walls {
            // (Each in the middle of its stretch: the next piece of the edge goes on evenly.)
            let n = (p.distance(q) / POSTS).round() as usize;
            for k in 0..n {
                let at = p.lerp(q, (k as f32 + 0.5) / n as f32);
                m.beam(at + Vec3::Y * (d.wall_y - 0.05), at + Vec3::Y * d.rail_y, 0.09, rgba(steel));
            }
            g.part(Surface::Concrete).slab(p + Vec3::Y * d.wall_y, q + Vec3::Y * d.wall_y, d.wall_w, d.wall_h, rgba(mul(concrete, 0.9)));
        }
    }
}

/// Where a way crosses the highway well above or below it
/// (`Ground::underpasses`): the upper way's deck over the cut with parapets
/// and rails, and abutment walls either side of the lower way holding the
/// embankment back, stepped down to the ground beyond them. The walls run
/// from just outside the lower way's pavement to past the cut's edge, so the
/// drawn terrain's slope into the cut is inside them.
pub(super) fn underpasses(world: &World, probe: &crate::lot_ground::TerrainProbe, g: &mut Geometry, concrete: [f32; 3], steel: [f32; 3], ground: [f32; 3]) {
    let roads = &world.roads;
    for u in &world.ground.underpasses {
        let s = u.sin_angle();
        let opening = u.under_half_width + 0.6;
        // The deck bears on the walls a few meters either side.
        let carried = Carried::over(world, u, (opening + 4.0) / s);
        let (hw, spec, drop) = match carried.pieces.first().map(|&s| roads.segment(s)).filter(|s| s.is_street()) {
            // [r46-bends] As wide as the street with its sidewalks, the parapets along their
            // outer edges. (They stood in the middle of the sidewalks: whoever crossed on foot
            // walked through the wall.)
            Some(s) if !s.is_motorway() => (s.corridor_half_width(), BRIDGE_DECK.lower(STREET_DROP), BRIDGE_DROP + STREET_DROP),
            // A highway or ramp has its own concrete barrier along its edge (`street`): a
            // parapet there stood in the same place, the two boxes flickering through each
            // other. It keeps the rail, on the barrier (0.8 m high, 0.4 m thick). ([r47-small]
            // And its deck ends there: 1.6 m of bare slab stuck out behind it.)
            Some(s) => (s.half_width() + 0.45, Deck { rail_in: 0.25, rail_y: 0.88, walls: false, ..BRIDGE_DECK }, BRIDGE_DROP),
            None => (u.over_half_width + 0.4, BRIDGE_DECK, BRIDGE_DROP),
        };
        // The parapet stands beside the way as far as that goes, but not in the mouth of
        // another one or across its sidewalks: on the side that one leaves to.
        let nodes: Vec<_> = carried.pieces.iter().flat_map(|&s| [roads.segment(s).a, roads.segment(s).b]).collect();
        let mouth = |p: Vec2, z: f32| {
            let out = p - carried.beside(p).0;
            roads.segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0)).any(|o| {
                let (s, (a, b), own) = (roads.segment(o), roads.segment_points(o), carried.pieces.contains(&o));
                let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
                let wide = s.half_width() + if own { 0.0 } else { s.widths().pavement };
                let leaves = || [(s.a, b - a), (s.b, a - b)].into_iter().find(|(n, _)| nodes.contains(n)).is_none_or(|(_, away)| away.dot(out) > 0.0);
                !s.tunnel && q.distance(p) < wide && (own || leaves()) && (world.road_height(o, t) - z).abs() < 1.5
            })
        };
        let stands = |a: glam::Vec3, b: glam::Vec3| {
            let n = (a.distance(b) / 0.5).ceil().max(1.0);
            let on = |k: f32| {
                let p = a.lerp(b, (k + 0.5) / n);
                let at = Vec2::new(p.x, p.z);
                nd_sim::geom::distance_to_polyline(at, &carried.way) < hw && !mouth(at, p.y)
            };
            (0..n as i32).map(|k| k as f32).filter(|&k| on(k)).map(|k| (k / n, (k + 1.0) / n)).fold(Vec::new(), |mut out: Vec<(f32, f32)>, s| {
                match out.last_mut() {
                    Some(last) if last.1 >= s.0 - 1e-4 => last.1 = s.1,
                    _ => out.push(s),
                }
                out
            })
        };
        let zs: Vec<f32> = carried.zs.iter().map(|z| z - drop).collect();
        deck_run(g, &carried.line, &zs, false, hw, &spec, &stands, concrete, steel);
    }
    underpass_walls(world, probe, g, concrete, ground, &|_| true);
}

/// The way that a crossing carries over the lower one, some way to either side of it.
/// ([r46-bends] The deck lay straight along the way's direction at the crossing: where a
/// street bends over the cut, the parapet ran across its sidewalk and ended in its lanes.)
struct Carried {
    /// Its pieces, the one at the crossing first.
    pieces: Vec<nd_sim::roads::SegmentId>,
    way: Vec<Vec2>,
    /// That line and, where the way ends before, straight on; and the way's heights there,
    /// with a point at every bend and wherever the grade changes (the crossing may be the
    /// crest of a way lifted over the other).
    line: Vec<Vec2>,
    zs: Vec<f32>,
}

impl Carried {
    /// The place on the line nearest to `p`, and how high the way is there.
    fn beside(&self, p: Vec2) -> (Vec2, f32) {
        let legs = self.line.windows(2).zip(self.zs.windows(2)).map(|(l, z)| {
            let (t, q) = nd_sim::roads::project_on_segment(p, l[0], l[1]);
            (q, z[0] + (z[1] - z[0]) * t)
        });
        legs.min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p))).unwrap_or((self.line[0], self.zs[0]))
    }

    /// What crossing `u` carries, `reach` to either side of it.
    fn over(world: &World, u: &nd_sim::landscape::Underpass, reach: f32) -> Self {
        let roads = &world.roads;
        let mut pieces = Vec::new();
        let ahead = |sid: nd_sim::roads::SegmentId, dir: Vec2| {
            let (s, (a, b)) = (roads.segment(sid), roads.segment_points(sid));
            if (b - a).dot(dir) > 0.0 { s.b } else { s.a }
        };
        // From the crossing one way: the points on the carried way, and how many they are.
        let mut half = |mut dir: Vec2| -> (Vec<(Vec2, f32)>, usize) {
            let about = Vec2::splat(2.0);
            let mut on = roads
                .segments_in_box(u.at - about, u.at + about)
                .filter(|&o| {
                    let (a, b) = roads.segment_points(o);
                    let (t, q) = nd_sim::roads::project_on_segment(u.at, a, b);
                    let s = roads.segment(o);
                    s.alive && !s.tunnel && q.distance(u.at) < 1.0 && (b - a).normalize_or_zero().dot(dir).abs() > 0.9 && (world.road_height(o, t) - u.over_z).abs() < 2.0
                })
                .max_by(|&x, &y| {
                    let far = |s| roads.node(ahead(s, dir)).pos.dot(dir);
                    far(x).total_cmp(&far(y))
                });
            let here = on.map_or(u.over_z, |s| {
                let (a, b) = roads.segment_points(s);
                world.road_height(s, nd_sim::roads::project_on_segment(u.at, a, b).0)
            });
            let (mut at, mut left, mut out) = (u.at, reach, vec![(u.at, here)]);
            while let Some(sid) = on.take() {
                pieces.push(sid);
                let (node, (a, b)) = (ahead(sid, dir), roads.segment_points(sid));
                let end = roads.node(node).pos;
                let len = at.distance(end).min(left);
                if len > 0.05 {
                    dir = (end - at) / at.distance(end);
                    let n = (len / 1.5).ceil() as i32;
                    out.extend((1..=n).map(|k| at + dir * (len * k as f32 / n as f32)).map(|p| (p, world.height_on(sid, nd_sim::roads::project_on_segment(p, a, b).0, p))));
                }
                (at, left) = (end, left - len);
                if left > 0.05 {
                    // On along the way that goes on straightest (one raised has its own deck).
                    let next = roads.node(node).segments.iter().copied().filter(|&o| {
                        let s = roads.segment(o);
                        o != sid && s.alive && !s.tunnel && !s.bridge && !s.viaduct && s.kind == roads.segment(sid).kind
                    });
                    on = next.map(|o| (o, roads.away_dir(o, node).dot(dir))).filter(|x| x.1 > 0.5).max_by(|x, y| x.1.total_cmp(&y.1)).map(|x| x.0);
                }
            }
            let n = out.len();
            if left > 0.05 {
                let (p, z) = out[n - 1];
                out.push((p + dir * left, z));
            }
            (out, n)
        };
        let ((back, m), (on, n)) = (half(-u.over_dir), half(u.over_dir));
        let way: Vec<Vec2> = back[..m].iter().rev().chain(&on[1..n]).map(|p| p.0).collect();
        let all: Vec<(Vec2, f32)> = back.iter().rev().chain(&on[1..]).copied().collect();
        let keep = |k: usize| {
            k == 0 || k + 1 == all.len() || {
                let [a, b, c] = [all[k - 1], all[k], all[k + 1]];
                let share = b.0.distance(a.0) / (b.0.distance(a.0) + c.0.distance(b.0)).max(1e-3);
                (a.1 + (c.1 - a.1) * share - b.1).abs() > 0.002 || (b.0 - a.0).angle_to(c.0 - b.0).abs() > 0.01
            }
        };
        let (line, zs) = (0..all.len()).filter(|&k| keep(k)).map(|k| all[k]).unzip();
        Self { pieces, way, line, zs }
    }
}

/// [r27-junctionlook] The abutment and wing walls of every underpass along
/// its lower way; returns the area (m2) of their flat concrete copings
/// deeper than a metre whose middle lies `within` (the aprons beside the
/// lower way). Under the upper way's deck the wall is the bridge's seat,
/// solid concrete back to the cut's edge; beyond the deck (Harvey
/// 2026-12-03: "a big flat concrete apron under the bridge") only the wall
/// and a half-metre coping are concrete, and the fill behind it is a grass
/// bank (`ground`, the land's colour) from the coping down to the ground at
/// the cut's edge.
pub(super) fn underpass_walls(world: &World, probe: &crate::lot_ground::TerrainProbe, g: &mut Geometry, concrete: [f32; 3], ground: [f32; 3], within: &dyn Fn(Vec2) -> bool) -> f32 {
    use glam::Vec3;
    let all = &world.ground.underpasses;
    let mut apron = 0.0f32;
    let grass = rgba(ground);
    for (i, u) in all.iter().enumerate() {
        // Both carriageways of the highway cut the same street: its walls
        // are drawn once, by the first.
        let drawn = |p: Vec2| all[..i].iter().any(|o| o.under_dir.dot(u.under_dir).abs() > 0.999 && o.in_cut(p));
        // [r44-bends] So those walls stand under the decks of both: they knew
        // only the first's, and where the other lies lower their grass bank
        // ran across its lanes.
        // [r46-bends] Along each deck as it bends, at the way's own height: with the
        // direction and the grade it has at the crossing, the walls stood over lanes beyond.
        let opening = u.under_half_width + 0.6;
        let back = u.cut_half_width + 8.5;
        let decks = all.iter().filter(|o| o.under_dir.dot(u.under_dir).abs() > 0.999 && u.in_cut(o.at));
        let over: Vec<(&nd_sim::landscape::Underpass, Carried)> = decks.map(|o| (o, Carried::over(world, o, (back + o.over_corridor_half_width) / o.sin_angle() + 4.0))).collect();
        // How far outside of a deck (the way's corridor and a metre) `p` is, and the way's height there.
        let off_deck = |(o, way): &(&nd_sim::landscape::Underpass, Carried), p: Vec2| {
            let (q, z) = way.beside(p);
            (q.distance(p) - o.over_corridor_half_width - 1.0, z)
        };
        let own = over.iter().find(|o| std::ptr::eq(o.0, u));
        // The ways on the ground about the cut: which, half their width, ends.
        let about = Vec2::splat(u.cut_half_length + back + 12.0);
        let ways: Vec<(nd_sim::roads::SegmentId, f32, Vec2, Vec2)> = world
            .roads
            .segments_in_box(u.at - about, u.at + about)
            .filter(|&o| {
                let s = world.roads.segment(o);
                s.alive && !s.tunnel && !s.bridge && !s.viaduct
            })
            .map(|o| {
                let (oa, ob) = world.roads.segment_points(o);
                (o, world.roads.segment(o).half_width(), oa, ob)
            })
            .collect();
        // Abutment and wing walls along the lower way, their tops following
        // the embankment beyond them down to its toe.
        let across = Vec2::new(-u.under_dir.y, u.under_dir.x);
        let step = 3.0;
        let steps = (u.cut_half_length / step).ceil() as i32;
        let wall = rgba(mul(concrete, 0.78));
        let coping = rgba(mul(concrete, 0.7));
        for sgn in [1.0f32, -1.0] {
            let at = |along: f32, lat: f32, y: f32| {
                let p = u.at + u.under_dir * along + across * sgn * lat;
                Vec3::new(p.x, y, p.y)
            };
            // The wall's top at each station, at the wall and at the cut's
            // edge: the highest ground it holds back there, never above the
            // ways carried over. [r44-bends] Those may fall away within that
            // depth: level all the way, it stood up through their lanes.
            let tops = |along: f32| -> [f32; 2] {
                let base = u.at + u.under_dir * along;
                let point = |lat: f32| base + across * sgn * lat;
                let ground = [0.5f32, 0.75, 1.0]
                    .iter()
                    .map(|f| opening + (back - opening) * f)
                    .chain([back + 4.0])
                    .map(|o| world.ground_height(point(o)))
                    .fold(f32::MIN, f32::max);
                let [near, middle, far] = [opening, (opening + back) * 0.5, back].map(|lat| {
                    let near = over.iter().map(|o| off_deck(o, point(lat))).filter(|d| d.0 < 3.0).map(|d| d.1).reduce(f32::min);
                    near.or_else(|| own.map(|o| off_deck(o, point(lat)).1)).unwrap_or(u.over_z) - 0.15
                });
                [near, far.min(2.0 * middle - near)].map(|way| ground.min(way).max(u.under_z_at(along)))
            };
            for k in -steps..steps {
                let (a0, a1) = (k as f32 * step, (k + 1) as f32 * step);
                if drawn(u.at + u.under_dir * (a0 + a1) * 0.5) {
                    continue;
                }
                let (f0, f1) = (u.under_z_at(a0), u.under_z_at(a1));
                let ([t0, e0], [t1, e1]) = (tops(a0), tops(a1));
                if (t0 - f0).max(t1 - f1) < 0.4 {
                    continue;
                }
                // [r15-hillside] Not across another way: a slip road
                // running down beside the lower way passed through the
                // wing wall (the photographer's "sliver ramp through the
                // abutment" at Route 88 / Neon Parade). [r44-bends] Looked
                // for every 2 m (a slip road is 6.5 m wide), at whatever
                // height it runs, the lower way's twin carriageway as well:
                // the grass bank of the one lay across the other's lanes.
                // Only what the deck carries, and a ramp merging with that
                // under its edge, lies over the wall.
                let depth = ((back - opening) / 2.0).ceil() as i32;
                let crosses = (0..=depth).flat_map(|i| [a0, (a0 + a1) * 0.5, a1].map(|al| (al, opening + (back - opening) * i as f32 / depth as f32))).any(|(al, lat)| {
                    let p = u.at + u.under_dir * al + across * sgn * lat;
                    ways.iter().any(|&(o, half, oa, ob)| {
                        let (t, q) = nd_sim::roads::project_on_segment(p, oa, ob);
                        q.distance(p) < half + 0.5 && {
                            let z = world.road_height(o, t);
                            !over.iter().map(|o| off_deck(o, p)).any(|(off, deck)| off < 0.0 && (-3.5..1.5).contains(&(z - deck)))
                        }
                    })
                });
                if crosses {
                    continue;
                }
                let (b0, b1) = (f0 - 0.6, f1 - 0.6);
                let out = Vec3::new(across.x * sgn, 0.0, across.y * sgn);
                // Under a deck (the upper way's corridor and a metre)?
                let mid = u.at + u.under_dir * (a0 + a1) * 0.5 + across * sgn * (opening + back) * 0.5;
                let under_deck = over.iter().any(|o| off_deck(o, mid).0 < 0.0);
                let m = g.part(Surface::Concrete);
                // Face to the lower way.
                m.quad_facing([at(a0, opening, b0), at(a1, opening, b1), at(a1, opening, t1), at(a0, opening, t0)], -out, wall);
                if under_deck {
                    // The bridge seat: back into the fill, coping on top.
                    m.quad_facing([at(a0, back, b0), at(a1, back, b1), at(a1, back, e1), at(a0, back, e0)], out, wall);
                    m.quad_facing([at(a0, opening, t0), at(a1, opening, t1), at(a1, back, e1), at(a0, back, e0)], Vec3::Y, coping);
                    if within(mid) {
                        apron += step * (back - opening);
                    }
                    continue;
                }
                // A coping, then a grass bank down to the drawn ground at
                // the cut's edge (never over the coping), closed at the back.
                let c = opening + 0.5;
                let ground_at = |al: f32| probe.height(u.at + u.under_dir * al + across * sgn * back);
                let (g0, g1) = (ground_at(a0).min(t0).min(e0), ground_at(a1).min(t1).min(e1));
                m.quad_facing([at(a0, opening, t0), at(a1, opening, t1), at(a1, c, t1), at(a0, c, t0)], Vec3::Y, coping);
                m.quad_facing([at(a0, c, b0), at(a1, c, b1), at(a1, c, t1), at(a0, c, t0)], out, wall);
                m.quad_facing([at(a0, back, b0), at(a1, back, b1), at(a1, back, g1), at(a0, back, g0)], out, wall);
                let bank = g.part(Surface::Dirt);
                bank.quad_facing([at(a0, c, t0 - 0.02), at(a1, c, t1 - 0.02), at(a1, back, g1), at(a0, back, g0)], Vec3::Y, grass);
            }
        }
    }
    apron
}

/// Ways the player raised off the ground: the raised footpaths' decks with
/// their parapets and rails (a street's or a track's is cut from the way as it
/// is drawn: `street::street_decks`), and the concrete columns under them all.
/// A way the player drew raised stands on the columns placed for it
/// (`World::pillars`: shifted along it to clear the roads and buildings
/// underneath); a way hoisted by the grading alone (a highway lifted over a
/// street) gets one every 24 m or so wherever the deck stands clear of the
/// ground.
pub fn viaducts(world: &World, g: &mut Geometry, concrete: [f32; 3], steel: [f32; 3]) {
    let roads = &world.roads;
    // [walk-crossings] Raised footpaths are drawn a run at a time, so a
    // walkway turning a corner is one deck with unbroken parapets (G14)
    // rather than two slabs whose rails cross.
    let (lanes, in_park) = (lanes_at(world), parks_at(world));
    let runs = path_runs(world);
    let floors = Floors::of(world, &runs);
    for (k, r) in runs.iter().enumerate() {
        if let ([a, b], true) = (&r.pts[..], r.stub) {
            // Its own short deck, no parapets.
            let [a, b] = [(a, r.zs[0]), (b, r.zs[1])].map(|(p, z)| glam::Vec3::new(p.x, z - 0.02, p.y));
            g.part(Surface::Concrete).slab(a, b, r.hw * 2.0, VIADUCT_DECK.thick, rgba(concrete));
            continue;
        }
        deck_run(g, &r.pts, &r.zs, r.closed, r.hw, &VIADUCT_DECK, &|a, b| floors.stands(k, a, b), concrete, steel);
        r.columns.iter().for_each(|c| stand(g, c, false, &lanes, &in_park, concrete));
    }
    street_columns(world, g, &lanes, &in_park, concrete);
    for p in &world.pillars {
        // The deck over it: the raised way it carries, nearest first.
        let deck = roads
            .segments_in_box(p.at - Vec2::splat(p.half_width + 2.0), p.at + Vec2::splat(p.half_width + 2.0))
            .filter(|&s| roads.segment(s).viaduct)
            .map(|s| {
                let (a, b) = roads.segment_points(s);
                let (t, q) = nd_sim::roads::project_on_segment(p.at, a, b);
                (s, t, q.distance(p.at))
            })
            .filter(|&(_, _, d)| d < p.half_width)
            .min_by(|x, y| x.2.total_cmp(&y.2));
        let Some((sid, t, _)) = deck else { continue };
        let c = Column { at: p.at, dir: p.dir, top: world.road_height(sid, t) - 1.2, foot: world.ground_height(p.at), hw: p.half_width };
        stand(g, &c, true, &lanes, &in_park, concrete);
    }
}

/// [r19-polish] (NF7) How high the ground is at a point on a park's lot: a
/// column standing there gets a paved footing (`park_footing`) instead of rising
/// bare out of the lawn, [r46-parks] on the ground the park's lots share. Lots
/// binned by their bounds once per call.
fn parks_at(world: &World) -> impl Fn(Vec2) -> Option<f32> + '_ {
    let parks: Vec<(Vec2, Vec2, nd_sim::LotId, &[Vec2])> = world
        .lots
        .iter()
        .filter(|(_, l)| l.park.is_some() && l.polygon.len() >= 3)
        .map(|(id, l)| {
            let (lo, hi) = nd_sim::geom::bounds(&l.polygon);
            (lo, hi, id, l.polygon.as_slice())
        })
        .collect();
    move |p: Vec2| {
        let on = |(lo, hi, _, poly): &&(Vec2, Vec2, nd_sim::LotId, &[Vec2])| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y && nd_sim::zoning::point_in_polygon(p, poly);
        parks.iter().find(on).map(|&(_, _, id, _)| crate::lot_ground::park_floor(world, id).map_or_else(|| world.ground_height(p), |f| f.at(p)))
    }
}

/// [r19-polish] (NF7) A square of paving round a column's foot where it
/// stands in a park, with a low concrete kerb: the walkway's square piers
/// rose bare out of the lawn ("stuff under the footbridge").
fn park_footing(g: &mut Geometry, at: Vec2, yaw: f32, w: f32, foot: f32, concrete: [f32; 3]) {
    use glam::Vec3;
    let (along, across) = (1.6 + 2.4, w + 2.4);
    g.part(Surface::Paving).boxed(Vec3::new(at.x, foot + 0.05, at.y), Vec3::new(along, 0.18, across), yaw, rgba(mul(concrete, 1.08)));
    g.part(Surface::Concrete).boxed(Vec3::new(at.x, foot + 0.04, at.y), Vec3::new(along + 0.3, 0.16, across + 0.3), yaw, rgba(mul(concrete, 0.72)));
}

/// Columns under the raised streets and tracks, piece by piece, where none were
/// placed for them (`World::pillars`).
fn street_columns(world: &World, g: &mut Geometry, lanes: &dyn Fn(Vec2, f32, f32) -> bool, in_park: &dyn Fn(Vec2) -> Option<f32>, concrete: [f32; 3]) {
    let roads = &world.roads;
    for (s, sg) in roads.alive_segments().filter(|(_, s)| s.viaduct && s.kind != nd_sim::roads::RoadKind::Path) {
        let planned = roads.node(sg.a).level.max(roads.node(sg.b).level) >= nd_sim::roads::VIADUCT_LEVEL && !world.pillars.is_empty();
        if !planned {
            let (a, b) = roads.segment_points(s);
            span_columns(a, b, &|t| world.road_height(s, t), sg.widths().deck, &|p| world.ground_height(p)).for_each(|c| stand(g, &c, false, lanes, in_park, concrete));
        }
    }
}

/// [walk-crossings] A raised path piece shorter than this (a stub left by
/// a join) does not break the run of deck it sits on.
const PATH_STUB: f32 = 3.0;

/// [walk-crossings] The decks of the raised footpaths, joined into runs
/// through every node where the walkway just carries on (two raised path
/// pieces meet, short stubs aside): each run one mitred deck with its
/// parapets and rails following it around the corners. Where three or more
/// meet each run ends square, as before.
pub(super) fn path_runs(world: &World) -> Vec<Run> {
    use nd_sim::roads::{NodeId, RoadKind, SegmentId};
    let roads = &world.roads;
    let raised_path = |s: SegmentId| roads.try_segment(s).is_some_and(|sg| sg.viaduct && sg.kind == RoadKind::Path);
    let long = |s: SegmentId| {
        let (a, b) = roads.segment_points(s);
        a.distance(b) >= PATH_STUB
    };
    // The raised path pieces at a node that count for the run (stubs not).
    let through = |n: NodeId| -> Vec<SegmentId> { roads.node(n).segments.iter().copied().filter(|&s| raised_path(s) && long(s)).collect() };
    let z_of = |n: NodeId| world.road_z.get(n.0 as usize).copied().unwrap_or(0.0);
    let mut runs = Vec::new();
    let mut done: std::collections::HashSet<SegmentId> = std::collections::HashSet::new();
    let pieces: Vec<SegmentId> = roads.alive_segments().filter(|(s, _)| raised_path(*s)).map(|(s, _)| s).collect();
    for &first in &pieces {
        if done.contains(&first) {
            continue;
        }
        let seg = roads.segment(first);
        let hw = seg.half_width() + 0.6;
        if !long(first) {
            done.insert(first);
            let (a, b) = roads.segment_points(first);
            runs.push(Run { pts: vec![a, b], zs: vec![z_of(seg.a), z_of(seg.b)], closed: false, hw, stub: true, columns: Vec::new() });
            continue;
        }
        // Grow the run both ways from `first` through nodes where exactly
        // two long raised path pieces meet.
        let mut nodes: std::collections::VecDeque<NodeId> = std::collections::VecDeque::from([seg.a, seg.b]);
        let mut pieces: std::collections::VecDeque<SegmentId> = std::collections::VecDeque::from([first]);
        done.insert(first);
        for forward in [true, false] {
            let mut prev_seg = first;
            loop {
                let n = if forward { *nodes.back().unwrap() } else { *nodes.front().unwrap() };
                let here = through(n);
                if here.len() != 2 {
                    break;
                }
                let Some(&next) = here.iter().find(|&&s| s != prev_seg) else { break };
                if done.contains(&next) {
                    break;
                }
                done.insert(next);
                let ns = roads.segment(next);
                let far = if ns.a == n { ns.b } else { ns.a };
                if forward {
                    nodes.push_back(far);
                    pieces.push_back(next);
                } else {
                    nodes.push_front(far);
                    pieces.push_front(next);
                }
                prev_seg = next;
            }
        }
        let closed = nodes.len() > 3 && nodes.front() == nodes.back();
        if closed {
            nodes.pop_back();
        }
        let mut pts: Vec<Vec2> = nodes.iter().map(|&n| roads.node(n).pos).collect();
        let mut zs: Vec<f32> = nodes.iter().map(|&n| z_of(n)).collect();
        // [r45-raised] How much of each piece is left (as shares of it from its
        // first node), and its height along it.
        let mut left = vec![(0.0f32, 1.0f32); pieces.len()];
        let forward = |i: usize| roads.segment(pieces[i]).a == nodes[i];
        let along = |i: usize, t: f32| world.road_height(pieces[i], if forward(i) { t } else { 1.0 - t });
        // [r1-roads] (K14) A footbridge joined to the path where it came
        // down to the street: the deck stays up and runs on into the
        // bridge's end (the bridge's stairs on the far side take walkers
        // down), not down its ramp to the kerb.
        let mut joined_end = [false; 2];
        if !closed && pts.len() >= 2 {
            let last = pts.len() - 1;
            for (end, (i, j)) in [(0usize, 1usize), (last, last - 1)].into_iter().enumerate() {
                let (n, r) = (nodes[i], nodes[j]);
                if let Some((f, k)) = world.walk.footbridges.iter().find_map(|f| f.path_join.filter(|pj| pj.1 == r && pj.2 == n).map(|pj| (f, pj.0))) {
                    pts[i] = f.top[k];
                    zs[i] = world.walk.floors.deck(f.top[k]);
                    joined_end[end] = true;
                }
            }
        }
        // [walk-crossings] A raised path that comes down onto a street ends
        // on its pavement, not out in the middle of the road (G12): the deck
        // stops at the back of the curb, where the walkers step off
        // (`path_foot`). [r45-raised] Its whole width does: where it came down
        // at a slant, a corner of it stood out over the lanes.
        if !closed {
            let ends = [(0usize, 1usize), (pts.len() - 1, pts.len() - 2)];
            for (e, (i, j)) in ends.into_iter().enumerate() {
                if joined_end[e] {
                    continue;
                }
                let n = if i == 0 { *nodes.front().unwrap() } else { *nodes.back().unwrap() };
                let street = roads.node(n).segments.iter().filter(|&&s| roads.segment(s).alive && roads.segment(s).is_street() && !roads.segment(s).fronts_nothing()).map(|&s| roads.segment(s).half_width()).fold(0.0f32, f32::max);
                if street <= 0.0 {
                    continue;
                }
                let (here, len) = (pts[i], pts[i].distance(pts[j]));
                let out = (pts[j] - here) / len.max(0.01);
                let curb = street + nd_sim::zoning::SIDEWALK * 0.5;
                let clear = |s: nd_sim::roads::SegmentId| {
                    let (a, b) = roads.segment_points(s);
                    let along = if a.distance(here) < b.distance(here) { b - a } else { a - b }.normalize_or_zero();
                    let (sin, cos) = (along.perp_dot(out).abs(), along.dot(out).max(0.0));
                    (curb + hw * cos) / sin.max(0.05)
                };
                let back = roads.node(n).segments.iter().filter(|&&s| roads.segment(s).alive && roads.segment(s).is_street()).map(|&s| clear(s)).fold(curb, f32::max);
                if len > curb + 1.0 {
                    let back = back.min(len - 1.0);
                    let piece = i.min(j);
                    let share = back / roads.node(nodes[piece]).pos.distance(roads.node(nodes[piece + 1]).pos);
                    if i == 0 {
                        left[piece].0 = share;
                        zs[i] = along(piece, share);
                    } else {
                        left[piece].1 = 1.0 - share;
                        zs[i] = along(piece, 1.0 - share);
                    }
                    pts[i] = here + out * back;
                }
            }
        }
        // The deck, with the heights between its nodes. (A piece that runs to a
        // footbridge's end now is level over that and around the corner.)
        let joined = |i: usize| joined_end[0] && i == 0 || joined_end[1] && i + 2 == pts.len();
        let (mut line, mut heights) = (Vec::new(), Vec::new());
        for (i, (&p, &z)) in pts.iter().zip(&zs).enumerate() {
            line.push(p);
            heights.push(z);
            if i + 1 < pts.len() && joined(i) {
                line.extend(nd_sim::walk::level_ends(p, pts[i + 1]));
                heights.extend([z, zs[i + 1]]);
            }
            let Some(&sid) = pieces.get(i).filter(|_| !joined(i)) else { continue };
            let mut inner: Vec<(f32, f32)> = world.road_inner.get(sid.0 as usize).into_iter().flatten().map(|&(t, z)| (if forward(i) { t } else { 1.0 - t }, z)).collect();
            inner.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (a, b) = (roads.node(nodes[i]).pos, roads.node(nodes[(i + 1) % nodes.len()]).pos);
            for (t, z) in inner.into_iter().filter(|x| x.0 > left[i].0 + 1e-3 && x.0 < left[i].1 - 1e-3) {
                line.push(a.lerp(b, t));
                heights.push(z);
            }
        }
        let planned = nodes.iter().any(|&n| roads.node(n).level >= nd_sim::roads::VIADUCT_LEVEL) && !world.pillars.is_empty();
        let mut columns = Vec::new();
        for i in (0..pts.len() - 1).filter(|_| !planned) {
            let (from, to) = left[i];
            let level = nd_sim::walk::level_ends(pts[i], pts[i + 1]);
            let joint = |t: f32| zs[i] + (zs[i + 1] - zs[i]) * nd_sim::geom::project_on_segment(pts[i].lerp(pts[i + 1], t), level[0], level[1]).0;
            let deck = |t: f32| if joined(i) { joint(t) } else { along(i, from + (to - from) * t) };
            columns.extend(span_columns(pts[i], pts[i + 1], &deck, hw, &|p| world.ground_height(p)));
        }
        runs.push(Run { pts: line, zs: heights, closed, hw, stub: false, columns });
    }
    runs
}

/// [walk-crossings] A deck along `pts` (heights `zs` at each point), `hw`
/// either side, mitred at every corner, with parapet walls and rails along
/// both edges where they `stand`. Its ends are square; a `closed` one has none.
#[allow(clippy::too_many_arguments)]
pub(crate) fn deck_run(g: &mut Geometry, pts: &[Vec2], zs: &[f32], closed: bool, hw: f32, d: &Deck, stands: Stands, concrete: [f32; 3], steel: [f32; 3]) {
    use glam::Vec3;
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mut run: Vec<(Vec2, f32)> = pts.iter().copied().zip(zs.iter().copied()).collect();
    if closed {
        run = std::iter::once(run[n - 1]).chain(run.iter().copied()).chain([run[0], run[1]]).collect();
    }
    let (line, hs): (Vec<Vec2>, Vec<f32>) = run.into_iter().unzip();
    // (A closed one's first point stands before it, its second after it.)
    let (first, last) = if closed { (1, n + 1) } else { (0, n - 1) };
    let edge = |o: f32| -> Vec<Vec3> { crate::mesh::offset_path(&line, o)[first..=last].iter().zip(&hs[first..=last]).map(|(p, z)| Vec3::new(p.x, z - 0.02, p.y)).collect() };
    let (l, r, c) = (edge(-hw), edge(hw), rgba(concrete));
    let down = Vec3::Y * d.thick;
    let m = g.part(Surface::Concrete);
    for i in 0..l.len() - 1 {
        m.quad_facing([l[i], l[i + 1], r[i + 1], r[i]], Vec3::Y, c);
        m.quad_facing([l[i] - down, r[i] - down, r[i + 1] - down, l[i + 1] - down], -Vec3::Y, c);
        for (e, out) in [(&l, -1.0f32), (&r, 1.0)] {
            let dir = (e[i + 1] - e[i]).normalize_or_zero();
            m.quad_facing([e[i] - down, e[i + 1] - down, e[i + 1], e[i]], Vec3::new(-dir.z, 0.0, dir.x) * out, c);
        }
    }
    if !closed {
        for (i, a, b) in [(0, first, first + 1), (n - 1, last, last - 1)] {
            let dir = (line[a] - line[b]).normalize_or_zero();
            m.quad_facing([l[i] - down, r[i] - down, r[i], l[i]], Vec3::new(dir.x, 0.0, dir.y), c);
        }
    }
    for s in [-1.0f32, 1.0] {
        for w in edge(s * (hw - d.rail_in)).windows(2) {
            // Along the edge at its own side's corner heights.
            parapet(g, w[0], w[1], d, stands, concrete, steel);
        }
    }
}

/// The columns under a deck from `a` to `b` (at the height `deck` gives for a
/// share of the way, `hw` wide to either side): one at each end and every 24 m
/// or so between, wherever it stands clear of the `ground` (a ramp's foot does
/// not).
pub fn span_columns<'a>(a: Vec2, b: Vec2, deck: &'a dyn Fn(f32) -> f32, hw: f32, ground: &'a dyn Fn(Vec2) -> f32) -> impl Iterator<Item = Column> + 'a {
    let len = a.distance(b);
    let spans = (len / 24.0).ceil().max(1.0) as i32;
    (0..=spans)
        .filter(move |_| len >= 0.3)
        .map(move |k| {
            let t = k as f32 / spans as f32;
            let at = a.lerp(b, t);
            Column { at, dir: (b - a) / len, top: deck(t) - 1.2, foot: ground(at), hw }
        })
        .filter(Column::stands)
}

/// One column: from the ground at `foot` up to the deck's underside at `top`,
/// under a way that runs along `dir` on a deck `hw` wide to either side.
pub struct Column {
    pub at: Vec2,
    pub dir: Vec2,
    pub top: f32,
    pub foot: f32,
    pub hw: f32,
}

impl Column {
    /// Is there room for one under the deck?
    fn stands(&self) -> bool {
        self.top - self.foot >= 1.0
    }

    /// Half its width across the way.
    fn half(&self) -> f32 {
        (self.hw * 0.35).clamp(1.2, 3.0) * 0.5
    }

    /// How far its crosshead reaches to either side.
    pub fn arms(&self) -> [f32; 2] {
        [self.hw * 0.85; 2]
    }

    /// The column, its crosshead reaching out as far as `arms` to either side,
    /// and its footing just showing above the ground.
    pub fn draw(&self, g: &mut Geometry, [left, right]: [f32; 2], footing: bool, concrete: [f32; 3]) {
        use glam::Vec3;
        if !self.stands() {
            return;
        }
        let (at, top, foot, w) = (self.at, self.top, self.foot, self.half() * 2.0);
        let yaw = self.dir.y.atan2(self.dir.x);
        let m = g.part(Surface::Concrete);
        m.boxed(Vec3::new(at.x, (top + foot) * 0.5, at.y), Vec3::new(1.6, top - foot, w), yaw, rgba(mul(concrete, 0.8)));
        if footing {
            m.boxed(Vec3::new(at.x, foot + 0.15, at.y), Vec3::new(2.6, 0.3, w + 1.0), yaw, rgba(mul(concrete, 0.7)));
        }
        let head = at + self.dir.perp() * ((right - left) * 0.5);
        m.boxed(Vec3::new(head.x, top - 0.35, head.y), Vec3::new(1.9, 0.7, left + right), yaw, rgba(mul(concrete, 0.85)));
    }
}

/// Headroom over a street, m: what hangs lower stands in the way there.
const HEADROOM: f32 = 2.5;

/// Whether the lanes (the paving of a path, the bed of a track) of some way of
/// the city lie at a point, at a height between two.
fn lanes_at(world: &World) -> impl Fn(Vec2, f32, f32) -> bool + '_ {
    let roads = &world.roads;
    move |p, lo, hi| {
        roads.segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0)).any(|s| {
            let ((a, b), seg) = (roads.segment_points(s), roads.segment(s));
            let (t, q) = nd_sim::roads::project_on_segment(p, a, b);
            !seg.tunnel && q.distance(p) < seg.half_width() && (lo..hi).contains(&world.road_height(s, t))
        })
    }
}

/// [r45-raised] A column of the city. Where a hairpin or a ramp passes close
/// under its own way, its crosshead ends beside the lower `lanes` instead of
/// lying across them, and a column that would stand in those lanes is left
/// out: the deck spans them.
fn stand(g: &mut Geometry, c: &Column, footing: bool, lanes: &dyn Fn(Vec2, f32, f32) -> bool, in_park: &dyn Fn(Vec2) -> Option<f32>, concrete: [f32; 3]) {
    let (across, half, lawn) = (c.dir.perp(), c.half(), in_park(c.at));
    let c = &Column { at: c.at, dir: c.dir, top: c.top, foot: lawn.unwrap_or(c.foot), hw: c.hw };
    if !c.stands() || [-half, 0.0, half].iter().any(|v| lanes(c.at + across * *v, c.foot - 1.5, c.top)) {
        return;
    }
    let arms = c.arms();
    let arm = |k: usize| {
        let (side, reach) = ([-1.0f32, 1.0][k], arms[k]);
        let steps = ((reach - half) / 0.25).ceil().max(0.0) as usize;
        (0..=steps).map(|i| (half + i as f32 * 0.25).min(reach)).find(|v| lanes(c.at + across * (side * v), c.top - 0.7 - HEADROOM, c.top)).map_or(reach, |v| (v - 0.25).max(half))
    };
    c.draw(g, [arm(0), arm(1)], footing, concrete);
    if lawn.is_some() {
        park_footing(g, c.at, c.dir.y.atan2(c.dir.x), half * 2.0, c.foot, concrete);
    }
}

/// What shows of the tunnels: a portal frame where each tunnel comes out
/// of the ground, retaining walls along the open cutting of its ramp, and
/// a ventilation shaft head on the surface every 150 m or so along it.
/// [r4-hillside] Least height of a bench's wall (`Hold::Bench`): below it
/// the verge meets the land without one.
pub const BENCH_WALL_MIN: f32 = 0.5;

pub fn tunnel_works(world: &World, probe: &crate::lot_ground::TerrainProbe, g: &mut Geometry, concrete: [f32; 3], steel: [f32; 3]) {
    use glam::Vec3;
    let roads = &world.roads;
    let z_of = |n: nd_sim::NodeId| world.road_z.get(n.0 as usize).copied().unwrap_or(0.0);
    let wall = rgba(mul(concrete, 0.75));
    let coping = rgba(mul(concrete, 0.6));
    for (sid, seg) in roads.alive_segments() {
        let (a, b) = roads.segment_points(sid);
        let (za, zb) = (z_of(seg.a), z_of(seg.b));
        let len = a.distance(b);
        if len < 0.5 {
            continue;
        }
        let dir = (b - a) / len;
        let yaw = dir.y.atan2(dir.x);
        if seg.tunnel {
            // Portals: where this tunnel piece meets a way that is not one.
            for (n, z) in [(seg.a, za), (seg.b, zb)] {
                let Some(o) = roads.node(n).segments.iter().copied().find(|&o| o != sid && roads.segment(o).alive && !roads.segment(o).tunnel) else { continue };
                let p = roads.node(n).pos;
                // Square to the ramp coming down to it (the bore may turn
                // at the portal).
                let os = roads.segment(o);
                let far = roads.node(if os.a == n { os.b } else { os.a }).pos;
                let out = (far - p).normalize_or_zero();
                // The bore has no pavements: the arch spans its walls.
                let behind = p - out * (PORTAL_HOLD * 0.5);
                let hill = world.landscape.height(behind).max(if world.landscape.is_flat() { 0.0 } else { BANK_HEIGHT });
                // [r44-bends] And under the ways over it: its lid lay across
                // the lanes of the highway above.
                let across = out.perp() * (seg.half_width() + 1.0);
                let hill = (0..=4)
                    .flat_map(|k| [-1.0f32, 0.0, 1.0].map(|s| p - out * (PORTAL_HOLD + nd_sim::landscape::GROUND_CELL) * (k as f32 * 0.25) + across * s))
                    .flat_map(|q| other_ways_over(roads, sid, q))
                    .filter(|&(over, _)| over != o)
                    .map(|(over, t)| world.road_height(over, t) - 0.25)
                    .filter(|top| *top > z + 4.0)
                    .fold(hill, f32::min);
                portal_arch(g, p, out, z, seg.half_width() + crate::street::TUNNEL_WALL, hill, wall, coping, rgba(mul(steel, 2.2)));
            }
            // Vent shafts on the surface along the bore.
            let vents = (len / 150.0).floor() as i32;
            for k in 1..=vents {
                let p = a.lerp(b, k as f32 / (vents + 1) as f32);
                // Not on a way crossing over the bore: the shaft head stood
                // in the lanes of the street above it.
                let on_way = roads.segments_in_box(p - Vec2::splat(30.0), p + Vec2::splat(30.0)).any(|o| {
                    let os = roads.segment(o);
                    if o == sid || os.tunnel || !os.alive {
                        return false;
                    }
                    let (oa, ob) = roads.segment_points(o);
                    let reach = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.5 } + 2.2;
                    nd_sim::roads::project_on_segment(p, oa, ob).1.distance(p) < reach
                });
                if on_way {
                    continue;
                }
                let gz = world.ground_height(p);
                g.part(Surface::Concrete).boxed(Vec3::new(p.x, gz + 1.2, p.y), Vec3::new(3.0, 2.4, 3.0), yaw, wall);
                g.part(Surface::Metal).boxed(Vec3::new(p.x, gz + 2.5, p.y), Vec3::new(2.6, 0.25, 2.6), yaw, rgba(mul(steel, 0.6)));
            }
            continue;
        }
    }
    earthwork_walls(world, probe, g, concrete);
}

/// [r15-hillside] Does `p` lie within another held way's walls (between
/// its face and the back of its held band), where the ground is held at
/// that way's level: a wall of this way standing there crossed the other's.
pub(super) fn in_other_band(world: &World, holds: &[Option<nd_sim::landscape::Hold>], sid: nd_sim::roads::SegmentId, p: Vec2) -> bool {
    let roads = &world.roads;
    roads.segments_in_box(p - Vec2::splat(30.0), p + Vec2::splat(30.0)).any(|o| {
        let os = roads.segment(o);
        if o == sid || !os.alive || os.tunnel || os.bridge || os.viaduct {
            return false;
        }
        let Some(hold) = holds.get(o.0 as usize).copied().flatten() else { return false };
        if hold == nd_sim::landscape::Hold::Bench {
            return false;
        }
        let (_, back) = nd_sim::landscape::held_band(os, hold);
        let (oa, ob) = roads.segment_points(o);
        let (t, q) = nd_sim::roads::project_on_segment(p, oa, ob);
        t > 0.0 && t < 1.0 && q.distance(p) < back - 0.5
    })
}

/// [r4-hillside] The verge of a way in a bench on a hillside, from the edge
/// of its paving (a street's pavement) to its walls' faces, at the way's
/// height: the ground mesh is cut out there (`holes::bench_holes`).
pub fn bench_verges(world: &World, probe: &crate::lot_ground::TerrainProbe, g: &mut Geometry, concrete: [f32; 3]) {
    use glam::Vec3;
    use nd_sim::landscape::Hold;
    let roads = &world.roads;
    let col = rgba(mul(concrete, 0.7));
    // [r19-hillground] The skirts closing the hole's edge: the walls' face.
    let skirt = rgba(mul(concrete, 0.75));
    let mut benches: Option<crate::holes::HoleSet> = None;
    let holds = super::earthwork_holds(world);
    let bench: Vec<bool> = holds.iter().map(|h| *h == Some(Hold::Bench)).collect();
    for (sid, seg) in roads.alive_segments() {
        if !bench[sid.0 as usize] {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        let len = a.distance(b);
        if len < 0.5 {
            continue;
        }
        let dir = (b - a) / len;
        let side = Vec2::new(-dir.y, dir.x);
        let (face, _) = nd_sim::landscape::held_band(seg, Hold::Bench);
        // From the paving's edge (a street's pavement is drawn with it).
        let from = if seg.is_street() { seg.corridor_half_width() } else { seg.half_width() } - 0.05;
        let steps = (len / 2.0).ceil().max(1.0) as usize;
        // [r44-bends] A point of the strip on side `sgn`, `d` off the way's
        // line, and the way's height for it: on the inside of a bend, where it
        // runs over the other leg's paving, no higher than that.
        let ends = [false, true].map(|at_b| super::earthworks::meets(world, &holds, sid, at_b));
        let strip = |s: f32, sgn: f32, d: f32| {
            let p = a + dir * s + side * (sgn * d);
            (p, super::earthworks::height_beside(world, sid, &ends, sgn, p, s))
        };
        // How far along each step starts and stops (a little past the ends,
        // under the next piece's verge).
        let step = |k: usize| if k == 0 { -0.3 } else if k == steps { len + 0.3 } else { len * k as f32 / steps as f32 };
        let m = g.part(Surface::Concrete);
        // [r19-hillground] (W2) The lower ways the verge reaches over (the
        // mouths of the streets meeting a ring on a hill): there it drops
        // to that way's surface (`verge_drop_in`) in half-metre cells, so it
        // neither roofs the lower way's mouth nor hangs over it with the
        // cut seen under it; the cell between slopes down like a kerb wall.
        let lower = lower_ways(world, &bench, sid, face + 1.0);
        // [r44-bends] A floor under its hole, as in a cutting: where the
        // strips drop away, or between the legs of a hairpin, the sky showed.
        if let Some(h) = crate::holes::bench_hole(world, sid) {
            super::earthworks::held_floor(&super::earthworks::Floor::new(world, &holds, sid, &h), &h, m, col);
        }
        for k in 0..steps {
            let (s0, s1) = (step(k), step(k + 1));
            for sgn in [-1.0f32, 1.0] {
                let v = |s: f32, d: f32| {
                    let (p, h) = strip(s, sgn, d);
                    Vec3::new(p.x, h + 0.03, p.y)
                };
                let whole = [v(s0, from), v(s1, from), v(s1, face), v(s0, face)];
                if whole[0].distance(whole[1]).max(whole[2].distance(whole[3])) < 0.01 {
                    // Past the corner of a bend.
                    continue;
                }
                // Flat where no lower way is near; else in cells.
                let drops = !lower.is_empty() && {
                    let probe_pts = (0..=4).flat_map(|i| (0..=4).map(move |j| (i as f32 / 4.0, j as f32 / 4.0)));
                    let mut any = false;
                    for (u, s) in probe_pts {
                        let (p, h) = strip(s0 + (s1 - s0) * u, sgn, from + (face - from) * s);
                        if verge_drop_in(world, &lower, p, h, 1.0).is_some() {
                            any = true;
                            break;
                        }
                    }
                    any
                };
                if !drops {
                    m.quad_facing(whole, Vec3::Y, col);
                    continue;
                }
                let (na, nc) = (((s1 - s0) / 0.5).ceil().max(1.0) as usize, ((face - from).max(0.0) / 0.5).ceil().max(1.0) as usize);
                let grid: Vec<Vec<Vec3>> = (0..=na)
                    .map(|i| {
                        (0..=nc)
                            .map(|j| {
                                let (p, r) = strip(s0 + (s1 - s0) * i as f32 / na as f32, sgn, from + (face - from) * j as f32 / nc as f32);
                                Vec3::new(p.x, verge_drop_in(world, &lower, p, r, 0.0).map_or(r + 0.03, |h| h - 0.02), p.y)
                            })
                            .collect()
                    })
                    .collect();
                for i in 0..na {
                    for j in 0..nc {
                        m.quad_facing([grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], Vec3::Y, col);
                    }
                }
            }
        }
        // [r19-hillground] (W2, PF8) The hole's edge closed down (or up) to
        // the drawn ground, wherever a wall does not: the 8 m ground mesh
        // cut at the wall's face stands metres off the verge there (where
        // the land under the walls' sample points did not call for a wall,
        // a wall piece was left out at a bend or junction, or a fill's
        // parapet stops at the verge), and the verge showed as a pale
        // sheet hanging over the slope with the sky or the hill's inside
        // seen through the gap under it.
        let benches = benches.get_or_insert_with(|| crate::holes::HoleSet::new(crate::holes::bench_holes(world)));
        let mut edges: Vec<(Vec2, Vec2, f32, f32, Vec2)> = Vec::new();
        for k in 0..steps {
            let (s0, s1) = (step(k), step(k + 1));
            // In quarters (half a metre or less), so one left out where
            // the ground beyond is another's leaves little open.
            for sgn in [-1.0f32, 1.0] {
                for h in 0..4 {
                    let ((p0, r0), (p1, r1)) = (strip(s0 + (s1 - s0) * h as f32 / 4.0, sgn, face), strip(s0 + (s1 - s0) * (h + 1) as f32 / 4.0, sgn, face));
                    if p0.distance(p1) > 0.001 {
                        edges.push((p0, p1, r0, r1, side * sgn));
                    }
                }
            }
        }
        // Across each end, 0.3 m past it, in pieces of half a metre or less.
        let across = (4.0 * face).ceil().max(1.0) as usize;
        for (end, out, r) in [(a - dir * 0.3, -dir, world.road_height(sid, 0.0)), (b + dir * 0.3, dir, world.road_height(sid, 1.0))] {
            for k in 0..across {
                let (s0, s1) = (-face + 2.0 * face * k as f32 / across as f32, -face + 2.0 * face * (k + 1) as f32 / across as f32);
                edges.push((end + side * s0, end + side * s1, r, r, out));
            }
        }
        for (e0, e1, r0, r1, out) in edges {
            // Not where the ground beyond is another bench's cut (its verge
            // carries on). (Another bench's band is not its way: the next
            // piece round a bend reaches past this one's face, and its cut
            // is checked.)
            let beyond = |p: Vec2| p + out * 0.1;
            let Some((t0, t1)) = super::earthworks::uncut(benches, e0, e1, out * 0.1) else { continue };
            let (e0, e1, r0, r1) = (e0.lerp(e1, t0), e0.lerp(e1, t1), r0 + (r1 - r0) * t0, r0 + (r1 - r0) * t1);
            // From the verge as drawn: dropped to a lower way beside it.
            let (r0, r1) = (verge_drop_in(world, &lower, e0, r0, 0.0).map_or(r0, |h| h - 0.05), verge_drop_in(world, &lower, e1, r1, 0.0).map_or(r1, |h| h - 0.05));
            // The ground there: a cut-out lot's floor (a lot under a fill
            // walls its back only up to the drawn ground, metres under the
            // verge), else the drawn mesh.
            let (m0, m1) = (
                probe.lot_floor_at(beyond(e0), None).unwrap_or_else(|| probe.height(e0)),
                probe.lot_floor_at(beyond(e1), None).unwrap_or_else(|| probe.height(e1)),
            );
            if (m0 - r0).abs() <= 0.1 && (m1 - r1).abs() <= 0.1 {
                continue;
            }
            // Just behind the face, so a wall standing there hides it; both
            // sides, seen from the way and from the slope.
            let (f0, f1) = (e0 + out * 0.03, e1 + out * 0.03);
            let (lo0, hi0) = (r0.min(m0) - 0.3, (r0 + 0.03).max(m0 + 0.05));
            let (lo1, hi1) = (r1.min(m1) - 0.3, (r1 + 0.03).max(m1 + 0.05));
            // Nor where it would stand up through another way's paving
            // beyond (a lower way there drops the verge to it instead). [r19-
            // hillground] Under a way's paving (a street above the verge
            // there, or a walkway's deck high over the cut: W2's ring under
            // 1601 and 1904) it closes the gap unseen from the way.
            // Under a way above the verge but below the drawn ground (a
            // street climbing past the cut's top) it stops at that way's
            // paving.
            let (o0, o1) = (other_way_surface(world, sid, &bench, beyond(e0)), other_way_surface(world, sid, &bench, beyond(e1)));
            if [(o0, r0), (o1, r1)].iter().any(|&(h, r)| h.is_some_and(|h| h < r + 0.03 - 0.05)) {
                continue;
            }
            let (hi0, hi1) = (o0.map_or(hi0, |h| hi0.min(h - 0.05)), o1.map_or(hi1, |h| hi1.min(h - 0.05)));
            if hi0 - lo0 < 0.35 && hi1 - lo1 < 0.35 {
                continue;
            }
            let q = [Vec3::new(f0.x, lo0, f0.y), Vec3::new(f1.x, lo1, f1.y), Vec3::new(f1.x, hi1, f1.y), Vec3::new(f0.x, hi0, f0.y)];
            let o3 = Vec3::new(out.x, 0.0, out.y);
            m.quad_facing(q, -o3, skirt);
            m.quad_facing(q, o3, skirt);
        }
    }
}

/// [r19-hillground] (W2) The lowest surface of the ways other than `sid`
/// (and the next piece of its bench, the benches flagged in `skip`) whose
/// paving covers `p`; `None` on none. [r45-raised] The paving itself, not the
/// half meter beside it that [`on_other_way`] adds: where a footpath meets a
/// street on a hillside, its next piece counted as another way, and the edge of
/// the land beside both stood open.
pub(crate) fn other_way_surface(world: &World, sid: nd_sim::roads::SegmentId, skip: &[bool], p: Vec2) -> Option<f32> {
    use nd_sim::roads::RoadKind;
    let roads = &world.roads;
    roads
        .segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0))
        .filter_map(|o| {
            let os = roads.segment(o);
            if o == sid || !os.alive || os.tunnel || (skip.get(o.0 as usize).copied().unwrap_or(false) && carries_on(roads, sid, o)) {
                return None;
            }
            let (oa, ob) = roads.segment_points(o);
            let reach = os.half_width()
                + match os.kind {
                    RoadKind::Path => crate::street::EDGE_STONE,
                    RoadKind::Rail => 0.0,
                    RoadKind::Street if os.fronts_nothing() => 0.6,
                    RoadKind::Street => nd_sim::zoning::SIDEWALK,
                };
            let (t, q) = nd_sim::roads::project_on_segment(p, oa, ob);
            // Where it just stops it goes no further than the sidewalk across
            // its end: a hole in the land behind the sidewalk lay open all
            // around the end of a footpath that stopped there.
            let across = if os.is_street() { reach - os.half_width() } else { 0.0 };
            let stops = |n: nd_sim::roads::NodeId| roads.node(n).segments.iter().filter(|s| roads.segment(**s).alive).count() == 1;
            let past = [(t <= 0.0, os.a, oa - ob), (t >= 1.0, os.b, ob - oa)].into_iter().any(|(end, n, on)| end && stops(n) && (p - q).dot(on.normalize_or_zero()) > across);
            (q.distance(p) < reach && !past).then(|| world.road_height(o, t))
        })
        .reduce(f32::min)
}

/// [r19-hillground] (W2) The ways (`verge_drop_candidate`) whose paving comes
/// within `r` of way `sid`'s line and lies somewhere lower than it.
pub(super) fn lower_ways(world: &World, bench: &[bool], sid: nd_sim::roads::SegmentId, r: f32) -> Vec<nd_sim::roads::SegmentId> {
    let roads = &world.roads;
    let (a, b) = roads.segment_points(sid);
    let (lo, hi) = (a.min(b) - Vec2::splat(r), a.max(b) + Vec2::splat(r));
    // (A way's paving reaches 12 m or less from its line.)
    let heights = |s: nd_sim::roads::SegmentId| (0..=8).map(|k| world.road_height(s, k as f32 / 8.0)).fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(z), h.max(z)));
    let (my_lo, my_hi) = heights(sid);
    roads
        .segments_in_box(lo - Vec2::splat(12.0), hi + Vec2::splat(12.0))
        .filter(|&o| verge_drop_candidate(roads, bench, sid, o))
        .filter(|&o| {
            // Near enough, and somewhere lower than this way.
            let (oa, ob) = roads.segment_points(o);
            let near = [oa, ob].iter().map(|&q| nd_sim::roads::project_on_segment(q, a, b).1.distance(q)).chain([a, b].iter().map(|&q| nd_sim::roads::project_on_segment(q, oa, ob).1.distance(q))).fold(f32::MAX, f32::min);
            let (o_lo, o_hi) = heights(o);
            near < r + 12.0 && o_lo < my_hi - 0.1 && o_hi > my_lo - 10.0
        })
        .collect()
}

/// [r19-hillground] (W2) May the verge of bench way `sid` drop to way `o`'s
/// surface where it reaches over it: a way on the ground (not a tunnel,
/// bridge or viaduct deck) that is not the next piece of the same bench
/// (whose verge carries on at its own height). [r44-bends] Another bench way
/// it meets counts: a footpath's strip lay over the lanes of the ring that
/// it climbs away from.
fn verge_drop_candidate(roads: &nd_sim::roads::RoadNetwork, bench: &[bool], sid: nd_sim::roads::SegmentId, o: nd_sim::roads::SegmentId) -> bool {
    let os = roads.segment(o);
    if o == sid || !os.alive || os.tunnel || os.bridge || os.viaduct || (bench.get(o.0 as usize).copied().unwrap_or(false) && leads_on(roads, sid, o)) {
        return false;
    }
    // Not a way passing under this one (an underpass: its own cut and deck).
    let me = roads.segment(sid);
    let shares = [os.a, os.b].iter().any(|n| *n == me.a || *n == me.b);
    let ((a, b), (oa, ob)) = (roads.segment_points(sid), roads.segment_points(o));
    shares || nd_sim::geom::segment_intersection(a, b, oa, ob).is_none()
}

/// Do ways `sid` and `o` go on into each other, the only two at their node?
fn carries_on(roads: &nd_sim::roads::RoadNetwork, sid: nd_sim::roads::SegmentId, o: nd_sim::roads::SegmentId) -> bool {
    joint(roads, sid, o).is_some()
}

/// The node where ways `sid` and `o` are the only two.
fn joint(roads: &nd_sim::roads::RoadNetwork, sid: nd_sim::roads::SegmentId, o: nd_sim::roads::SegmentId) -> Option<nd_sim::roads::NodeId> {
    let (me, os) = (roads.segment(sid), roads.segment(o));
    [os.a, os.b].into_iter().find(|n| (*n == me.a || *n == me.b) && roads.node(*n).segments.iter().filter(|s| roads.segment(**s).alive).count() == 2)
}

/// [r44-bends] Does way `sid` go on into way `o`, straight or around a bend
/// ([`carries_on`]), and not right back over it: the floor and the strips of a
/// path climbing in hairpins stood over the lanes of the street it leaves.
/// [r45-pads] Or into it by way of the pieces between, as far as they all lead
/// on: around a ring of 10 m pieces the one after the next counted as another,
/// lower way, and the floor beside the ring dipped under that at every joint,
/// its sides open to the sky.
pub(super) fn leads_on(roads: &nd_sim::roads::RoadNetwork, sid: nd_sim::roads::SegmentId, o: nd_sim::roads::SegmentId) -> bool {
    let far = |s: nd_sim::roads::SegmentId, n| if roads.segment(s).a == n { roads.segment(s).b } else { roads.segment(s).a };
    let pos = |n: nd_sim::roads::NodeId| roads.node(n).pos;
    [roads.segment(sid).a, roads.segment(sid).b].into_iter().any(|end| {
        let way = pos(end) - pos(far(sid, end));
        let (mut n, mut from) = (end, sid);
        for _ in 0..LEADS_ON {
            let mut on = roads.node(n).segments.iter().copied().filter(|&s| s != from && roads.segment(s).alive);
            let (Some(next), None) = (on.next(), on.next()) else { return false };
            let to = far(next, n);
            if (pos(to) - pos(n)).dot(way) < 0.0 {
                return false;
            }
            if next == o {
                return true;
            }
            (n, from) = (to, next);
        }
        false
    })
}

/// How many pieces on from a way are looked at (those near enough to lie
/// under its verge, however short).
const LEADS_ON: usize = 12;

/// [r19-hillground] (W2) The surface of the lowest way among `ways` whose
/// paving (and the margin `on_other_way` keeps) covers `p`, `margin` m
/// widened, when it lies between 0.1 and 10 m under a verge at `r`: the
/// verge drops to it there. (A way far under it passes in a cut of its own.)
pub(super) fn verge_drop_in(world: &World, ways: &[nd_sim::roads::SegmentId], p: Vec2, r: f32, margin: f32) -> Option<f32> {
    let roads = &world.roads;
    ways.iter()
        .filter_map(|&o| {
            let os = roads.segment(o);
            let (oa, ob) = roads.segment_points(o);
            let reach = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.6 } + 0.5 + margin;
            let (t, q) = nd_sim::roads::project_on_segment(p, oa, ob);
            if q.distance(p) >= reach {
                return None;
            }
            let h = world.road_height(o, t);
            (h < r - 0.1 && h > r - 10.0).then_some(h)
        })
        .reduce(f32::min)
}

/// [r19-hillground] (W2) The surface a bench way's verge is drawn at, at a
/// point `p` on it where the way is `r` high: `r`, or a lower way's
/// surface it reaches over (`verge_drop_in`). `bench` flags the ways in a
/// bench, by segment index. For probes.
pub fn bench_verge_height(world: &World, bench: &[bool], sid: nd_sim::roads::SegmentId, p: Vec2, r: f32) -> f32 {
    let roads = &world.roads;
    let ways: Vec<nd_sim::roads::SegmentId> = roads.segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0)).filter(|&o| verge_drop_candidate(roads, bench, sid, o)).collect();
    verge_drop_in(world, &ways, p, r, 0.0).map_or(r, |h| h - 0.05)
}

/// [sweep-visual] Does `p` stand on a way other than `sid` (its lanes, its
/// pavements, a little margin): no cutting wall goes there.
pub(super) fn on_other_way(roads: &nd_sim::roads::RoadNetwork, sid: nd_sim::roads::SegmentId, p: Vec2) -> bool {
    other_ways_over(roads, sid, p).next().is_some()
}

/// [r44-bends] [`on_other_way`], but not a way that passes over what stands
/// `top` high there: with that left out, the ground stood open under a street
/// on the hillside above. Nor one of `but`.
pub(super) fn on_other_way_under(world: &World, sid: nd_sim::roads::SegmentId, p: Vec2, top: f32, but: &[Option<nd_sim::roads::SegmentId>]) -> bool {
    // (The slab of a deck hangs down 1.4 m.)
    other_ways_over(&world.roads, sid, p).any(|(o, t)| !but.contains(&Some(o)) && world.road_height(o, t) < top + 1.6)
}

/// The ways other than `sid` whose paving (and a little margin) covers `p`,
/// and how far along them.
fn other_ways_over(roads: &nd_sim::roads::RoadNetwork, sid: nd_sim::roads::SegmentId, p: Vec2) -> impl Iterator<Item = (nd_sim::roads::SegmentId, f32)> + '_ {
    roads.segments_in_box(p - Vec2::splat(25.0), p + Vec2::splat(25.0)).filter_map(move |o| {
        let os = roads.segment(o);
        if o == sid || !os.alive || os.tunnel {
            return None;
        }
        let (oa, ob) = roads.segment_points(o);
        let reach = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.6 } + 0.5;
        let (t, q) = nd_sim::roads::project_on_segment(p, oa, ob);
        (q.distance(p) < reach).then_some((o, t))
    })
}

/// A tunnel mouth: a concrete headwall square across the way at `p`, facing
/// `out` (towards the open ramp), with an elliptical arch over the opening,
/// the arch's soffit run back through the wall's thickness, a coping along
/// the top and a lit band under the crown. The opening clears the
/// carriageway and its shoulders (`hw` either side); the bore's walls stand
/// behind the dark mouth.
/// Two posts and a lintel box stood here before and read as a blob.
#[allow(clippy::too_many_arguments)]
fn portal_arch(g: &mut Geometry, p: Vec2, out: Vec2, z: f32, hw: f32, hill: f32, wall: [f32; 4], coping: [f32; 4], lamp: [f32; 4]) {
    use glam::Vec3;
    if out == Vec2::ZERO {
        return;
    }
    let side = Vec2::new(-out.y, out.x);
    // Opening: half width, spring line and rise; the wall around it.
    let r = hw + 0.2;
    // Low enough that a tunnel drawn at the Tunnel preset's 8 m keeps its
    // headwall and lid at about the hill's surface.
    let spring = 4.4;
    let rise = (r * 0.3).clamp(1.0, 1.6);
    let wall_half = r + 1.6;
    let wall_top = spring + rise + 0.9;
    let foot = -0.4;
    let thick = 0.9;
    // A point of the headwall at `x` across (right of `out` positive) and
    // `y` up, on the face `t` along `out` (front +, back -).
    let at = |x: f32, y: f32, t: f32| {
        let q = p + side * x + out * t;
        Vec3::new(q.x, z + y, q.y)
    };
    // The opening's outline from the right foot round the arch to the left
    // foot, and for each point the matching point of the wall's outline
    // (straight out sideways below the spring line, up through the arch's
    // centre to the edge or the top above it).
    let n = 14;
    let mut opening: Vec<(f32, f32)> = vec![(r, foot), (r, spring)];
    for k in 1..n {
        let a = std::f32::consts::PI * k as f32 / n as f32;
        opening.push((r * a.cos(), spring + rise * a.sin()));
    }
    opening.push((-r, spring));
    opening.push((-r, foot));
    let outline: Vec<(f32, f32)> = opening
        .iter()
        .map(|&(x, y)| {
            if y <= spring + 1e-3 {
                return (x.signum() * wall_half, y);
            }
            // Along the ray from the arch's centre on the spring line.
            let (dx, dy) = (x, y - spring);
            let to_side = if dx.abs() > 1e-4 { wall_half / dx.abs() } else { f32::MAX };
            let to_top = (wall_top - spring) / dy;
            let k = to_side.min(to_top);
            (dx * k, spring + dy * k)
        })
        .collect();
    let o3 = Vec3::new(out.x, 0.0, out.y);
    let m = g.part(Surface::Concrete);
    for w in 0..opening.len() - 1 {
        let (a, b) = (opening[w], opening[w + 1]);
        let (c, d) = (outline[w], outline[w + 1]);
        for (t, face) in [(thick * 0.5, o3), (-thick * 0.5, -o3)] {
            m.quad_facing([at(a.0, a.1, t), at(b.0, b.1, t), at(d.0, d.1, t), at(c.0, c.1, t)], face, wall);
        }
        // The soffit (and the jambs), facing into the opening.
        let mid = Vec2::new((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        let inward = Vec2::new(-mid.x, if mid.y > spring { spring - mid.y } else { 0.0 }).normalize_or_zero();
        let inward3 = Vec3::new(side.x * inward.x, inward.y, side.y * inward.x);
        m.quad_facing([at(a.0, a.1, thick * 0.5), at(b.0, b.1, thick * 0.5), at(b.0, b.1, -thick * 0.5), at(a.0, a.1, -thick * 0.5)], inward3, wall);
    }
    // The wall's ends and top.
    for sgn in [-1.0f32, 1.0] {
        let x = sgn * wall_half;
        let s3 = Vec3::new(side.x * sgn, 0.0, side.y * sgn);
        m.quad_facing([at(x, foot, thick * 0.5), at(x, wall_top, thick * 0.5), at(x, wall_top, -thick * 0.5), at(x, foot, -thick * 0.5)], s3, wall);
    }
    // A coping a little proud of the wall, along the top.
    let c = p;
    let yaw = out.y.atan2(out.x);
    m.boxed(Vec3::new(c.x, z + wall_top + 0.2, c.y), Vec3::new(thick + 0.4, 0.4, wall_half * 2.0 + 0.4), yaw, coping);
    // A lit band under the crown, just inside the mouth.
    let lit = p - out * (thick * 0.5 + 0.3);
    g.part(Surface::Glow).boxed(Vec3::new(lit.x, z + spring + rise - 0.35, lit.y), Vec3::new(0.08, 0.2, r * 1.2), yaw, lamp);
    // The dark of the bore, across the opening just behind the wall: the
    // built ground is a height field and cannot overhang, so through the
    // arch one saw the hillside the tunnel runs into. The ground is held
    // at the road's level for a few metres in (`Ground::build`), out of
    // sight behind this, and a lid over that stretch, at the wall's top,
    // closes it from above.
    let back = -thick * 0.5 - 0.05;
    let dark = crate::buildings::parts::rgba(crate::buildings::parts::DARK);
    g.part(Surface::Matte).quad_facing([at(-r - 0.1, foot, back), at(r + 0.1, foot, back), at(r + 0.1, spring + rise + 0.1, back), at(-r - 0.1, spring + rise + 0.1, back)], o3, dark);
    // The lid lies at the hill's surface (`hill`, the natural ground over
    // the bore), never lower than the arch nor higher than the wall, and
    // reaches a cell past the held ground, over the slope up to the hill.
    let reach = PORTAL_HOLD + nd_sim::landscape::GROUND_CELL;
    let lid = p - out * (thick * 0.5 + reach * 0.5);
    let top = crate::mesh::clamp_safe(hill - z, spring + rise + 0.4, wall_top);
    g.part(Surface::Concrete).boxed(Vec3::new(lid.x, z + top - 0.3, lid.y), Vec3::new(reach, 0.6, wall_half * 2.0 + 2.0), yaw, coping);
}

/// How far into the hill behind a tunnel portal the built ground is held at
/// the road's level (`nd_sim::landscape::PORTAL_HOLD`), lidded by the portal.
const PORTAL_HOLD: f32 = nd_sim::landscape::PORTAL_HOLD;

/// [interchange] A bridge's abutment on the bank at `p`, the deck running
/// out over the water along `out` at height `z` (`hw` its half width): a
/// bank seat under the deck's end and wing walls running back along the
/// approach, down into the ground at `ground`. [r45-raised] Where another
/// way's paving lies over them (at the height `street` gives) they end under
/// it: a side street that falls away from the bridge's end had them standing
/// in its lanes.
#[allow(clippy::too_many_arguments)]
pub fn abutment(g: &mut Geometry, p: Vec2, out: Vec2, z: f32, hw: f32, ground: f32, street: &dyn Fn(Vec2) -> Option<f32>, concrete: [f32; 3]) {
    use glam::Vec3;
    let top = z - 1.4;
    let foot = ground - 1.0;
    if top - foot < 0.6 {
        return;
    }
    let yaw = out.y.atan2(out.x);
    // The seat: from just behind the deck's end to under it.
    let seat = p + out * 0.6;
    g.part(Surface::Concrete).boxed(Vec3::new(seat.x, (top + foot) * 0.5, seat.y), Vec3::new(2.4, top - foot, hw * 2.0 + 0.8), yaw, rgba(mul(concrete, 0.82)));
    // The wing walls, stepping down as they run back into the embankment.
    let side = Vec2::new(-out.y, out.x);
    for sgn in [-1.0f32, 1.0] {
        for k in 0..3 {
            let back = 1.5 + k as f32 * 2.5;
            let c = p - out * back + side * sgn * (hw + 0.25);
            let roof = [-1.25f32, 0.0, 1.25].iter().filter_map(|l| street(c + out * *l)).fold(f32::MAX, f32::min) - 0.15;
            let h = ((z - 0.1 - foot) * (1.0 - k as f32 * 0.3)).min(roof - foot);
            if h < 0.3 {
                continue;
            }
            g.part(Surface::Concrete).boxed(Vec3::new(c.x, foot + h * 0.5, c.y), Vec3::new(2.5, h, 0.5), yaw, rgba(mul(concrete, 0.86)));
        }
    }
}

/// Everything built in or over the water but its bridges
/// (`crate::bridges::bridges`), and the hot ground: dock piers with piles, bollards and the crane
/// boom, weirs where hydro plants take their water, tidal turbine
/// caissons, and steaming vents at the hot spots; in one geometry.
pub fn waterworks(world: &World, palette: &Palette) -> Geometry {
    let mut g = Geometry::default();
    for part in waterworks_parts(world, palette, &crate::lot_ground::TerrainProbe::new(world), f32::INFINITY) {
        g.append(&part);
    }
    g
}

/// [r44-ground] The side of the squares the works along the shore and the
/// cut lots' floors are drawn in, meters.
const WORKS_CELL: f32 = 512.0;

/// [r44-ground] All that is built in, over or against the ground, in pieces
/// (the works, every bridge, the retaining walls, the cut lots' floors and
/// sides), each made on whichever thread is free: a piece an edit did not
/// touch comes out as it was, to the bit, and the renderer keeps it. `probe`
/// is at `world`'s ground. None: `halt`ed.
pub fn ground_works(world: &World, palette: &Palette, probe: &crate::lot_ground::TerrainProbe, halt: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Geometry>> {
    let both = |(walls, earth): (MeshData, MeshData)| {
        let mut g = Geometry::default();
        *g.part(Surface::Concrete) = walls;
        *g.part(Surface::Dirt) = earth;
        g
    };
    let jobs: [&(dyn Fn() -> Vec<Geometry> + Sync); 4] = [
        &|| waterworks_parts(world, palette, probe, WORKS_CELL),
        &|| crate::bridges::bridges(world, palette),
        &|| if world.relief { vec![both(super::retaining_walls_with(world, palette, probe))] } else { Vec::new() },
        &|| crate::lot_ground::lot_ground_cells(palette, probe, WORKS_CELL).into_iter().map(|(earth, walls)| both((walls, earth))).collect(),
    ];
    let made = crate::par::par_map(&jobs, 2, |job| if halt() { Vec::new() } else { job() });
    (!halt()).then(|| made.into_iter().flatten().filter(|g| g.triangle_count() > 0).collect())
}

fn waterworks_parts(world: &World, palette: &Palette, probe: &crate::lot_ground::TerrainProbe, side: f32) -> Vec<Geometry> {
    let [concrete, steel] = deck_colors(palette);
    let open = super::open_ground_colour(palette);
    let flat = world.landscape.is_flat();
    type Part<'a> = &'a (dyn Fn(&mut Geometry) + Sync);
    // The flat map has no water: only what the player built up.
    let built: [Part; 3] = [&|g| viaducts(world, g, concrete, steel), &|g| tunnel_works(world, probe, g, concrete, steel), &|g| underpasses(world, probe, g, concrete, steel, open)];
    let land: [Part; 4] = [&|g| bench_verges(world, probe, g, concrete), &|g| port_docks(world, palette, g, concrete), &|g| water_plants(world, palette, g, concrete, steel), &|g| hot_vents(world, palette, g)];
    let parts: Vec<Part> = built.into_iter().filter(|_| !flat || world.relief).chain(land.into_iter().filter(|_| !flat)).collect();
    let mut out = crate::par::par_map(&parts, 2, |part| {
        let mut g = Geometry::default();
        part(&mut g);
        g
    });
    out.extend(super::way_edges::way_edges(world, palette, probe, side));
    if !flat {
        // [r15-water] Quay walls and banks where the shore was cut out.
        out.extend(crate::water_edge::water_edges_cells(world, palette, probe, side));
    }
    out
}

/// [r19-feat1] How far a dock still being built has got: `None` once it
/// is open (or for a dock with no building), else the quarters of its
/// site done, `0..=4` (0 while what stood there is still coming down).
pub fn dock_site_stage(world: &World, port: &nd_sim::ports::Port) -> Option<u8> {
    let b = port.building.and_then(|b| world.buildings.get(b))?;
    if b.operating() {
        return None;
    }
    let progress = if b.demolition.is_some() { 0.0 } else { b.construction.as_ref().map_or(1.0, |c| c.progress) };
    Some(((progress * 4.0).floor() as u8).min(4))
}

/// [r19-feat1] A key that changes when a dock site's pier grows a stage
/// (the works are redrawn then).
pub fn dock_sites_key(world: &World) -> u64 {
    world.ports.ports.values().fold(0u64, |h, p| h.wrapping_mul(31).wrapping_add(dock_site_stage(world, p).map_or(7, |s| s as u64 + 1)))
}

/// [sc-street] Radius of a dock's timber piles: 0.44 m through, inside the
/// 0.30-0.45 m butts of round timber piles (ASTM D25 classes). They were
/// 0.7 m through, a steel tube pile's size drawn in wood.
const DOCK_PILE_R: f32 = 0.22;

/// Dock piers on their piles: the shipping port's crane boom, the ferry
/// pontoon, and the marinas' and fishing ports' pontoons, quays and boats.
pub(super) fn port_docks(world: &World, palette: &Palette, g: &mut Geometry, concrete: [f32; 3]) {
    use glam::Vec3;
    let land = &world.landscape;
    // Dock piers.
    for port in world.ports.ports.values() {
        let (_, width) = port.kind.pier();
        let [root, tip] = port.pier;
        // [r19-feat1] A dock still a building site: its piles driven along
        // the whole pier, the deck laid out from the shore a quarter at a
        // time as the site goes on; no crane, pontoon, quays or lamps
        // until it opens. It used to stand whole from the first tick.
        if let Some(stage) = dock_site_stage(world, port) {
            let along = (tip - root).normalize_or_zero();
            let across = Vec2::new(-along.y, along.x);
            let len = root.distance(tip);
            let laid = len * stage as f32 / 4.0;
            let deck = BANK_HEIGHT + nd_sim::ports::PIER_DECK;
            if laid > 0.5 {
                let end = root + along * laid;
                g.part(Surface::Concrete).slab(Vec3::new(root.x, deck, root.y), Vec3::new(end.x, deck, end.y), width, 0.8, rgba(mul(concrete, 0.8)));
            }
            let piles = (len / 6.0) as i32;
            for k in 0..=piles {
                let at = k as f32 * 6.0;
                let p = root + along * at;
                // Piles under the laid deck reach it; the rest stand just
                // out of the water, waiting for theirs.
                let top = if at <= laid { deck - 0.6 } else { WATER_LEVEL + 1.2 };
                for s in [-0.45f32, 0.45] {
                    let q = p + across * width * s;
                    g.part(Surface::Wood).cylinder(q, DOCK_PILE_R, DOCK_PILE_R, WATER_LEVEL - 3.0, top, 6, rgba(mul(palette.wood, 0.6)));
                }
            }
            // A piling rig at the head of the work: a mast and its arm.
            let head = root + along * laid.max(2.0).min(len);
            let base = if laid > 0.5 { deck } else { BANK_HEIGHT };
            g.part(Surface::Metal).cylinder(head, 0.3, 0.3, base, base + 14.0, 6, rgba(palette.metal_paint(1)));
            let arm = head + along * 4.0;
            g.part(Surface::Metal).beam(Vec3::new(head.x, base + 13.5, head.y), Vec3::new(arm.x, base + 13.5, arm.y), 0.4, rgba(palette.metal_paint(1)));
            continue;
        }
        // [economy] A marina's pontoons float just off the water.
        let floating = port.kind.is_marina();
        // [r25-flags] One height for the mesh and whoever stands on it.
        let deck = port.deck_height();
        let r3 = Vec3::new(root.x, deck, root.y);
        let t3 = Vec3::new(tip.x, deck, tip.y);
        if floating {
            g.part(Surface::Wood).slab(r3, t3, width, 0.6, rgba(mul(palette.wood, 0.85)));
        } else {
            g.part(Surface::Concrete).slab(r3, t3, width, 0.8, rgba(mul(concrete, 0.95)));
        }
        let along = (tip - root).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let len = root.distance(tip);
        let piles = (len / 6.0) as i32;
        for k in 0..=piles {
            let p = root + along * (k as f32 * 6.0);
            for s in [-0.45f32, 0.45] {
                let q = p + across * width * s;
                g.part(Surface::Wood).cylinder(q, DOCK_PILE_R, DOCK_PILE_R, WATER_LEVEL - 3.0, deck - 0.6, 6, rgba(mul(palette.wood, 0.6)));
            }
        }
        g.lod(crate::surface::Lod::Mid, |g| {
            for q in bollards(port) {
                boats::bollard(g.part(Surface::Rust), q.with_y(deck), mul(palette.steel, 0.22));
            }
        });
        match port.kind {
            PortKind::ShippingPort => {
                // [r15-freight] (photo 2026-11-20 F6) The crane's boom from
                // the crane's middle to its hinge over the seaward legs; the
                // boom out over the berth is drawn apart, lowered while a
                // freighter is alongside and raised otherwise (nd_app
                // `sync_port_booms`). It was drawn here the pier's length
                // and 30 m more out, across the whole river.
                let (base, _) = port.crane_boom();
                let (hinge, _) = port.crane_hinge();
                g.part(Surface::Metal).beam(Vec3::new(base.x, 31.0, base.y), Vec3::new(hinge.x, 31.0, hinge.y), 1.4, rgba(palette.metal_paint(0)));
            }
            PortKind::FerryTerminal | PortKind::FerryTerminalLarge => {
                // [r25-viewdeck] (PT30-4) A waiting shelter on the deck: a
                // roof on posts over the middle of the pier, benches along
                // the side away from the boat, a lamp under the roof; the
                // queue for the gangway forms along the boat's side
                // (`nd_sim::standing::queue_place`).
                // [r46-boats] Nothing of it stands where a gangway comes down.
                let shelter = shelter(port);
                let [a, b] = shelter.roof.map(|t| tip - along * t);
                let roof = deck + nd_sim::ports::FERRY_SHELTER_ROOF;
                let half = width * 0.5 - 0.6;
                let boat = if (port.berth - root).dot(across) >= 0.0 { 1.0 } else { -1.0 };
                let yaw = along.y.atan2(along.x);
                g.part(Surface::Metal).slab(Vec3::new(a.x, roof + 0.08, a.y), Vec3::new(b.x, roof + 0.08, b.y), half * 2.0 + 0.6, 0.16, rgba(mul(palette.steel, 0.9)));
                for t in &shelter.posts {
                    for s in [-1.0f32, 1.0] {
                        let q = tip - along * *t + across * half * s;
                        g.part(Surface::Metal).cylinder(q, 0.07, 0.07, deck, roof, 6, rgba(mul(palette.steel, 0.6)));
                    }
                }
                // Benches on the far side, facing the boat, clear of the
                // bollards at the edge.
                for t in &shelter.benches {
                    let face = across * boat;
                    let m = tip - along * *t - face * (half - 0.55);
                    let long = PIER_BENCH * 2.0;
                    g.part(Surface::Wood).boxed(Vec3::new(m.x, deck + 0.45, m.y), Vec3::new(long, 0.06, 0.42), yaw, rgba(mul(palette.wood, 0.9)));
                    let back = m - face * 0.22;
                    g.part(Surface::Wood).boxed(Vec3::new(back.x, deck + 0.75, back.y), Vec3::new(long, 0.35, 0.05), yaw, rgba(palette.wood));
                    for e in [-0.8f32, 0.8] {
                        let leg = m + along * e;
                        g.part(Surface::Matte).boxed(Vec3::new(leg.x, deck + 0.22, leg.y), Vec3::new(0.06, 0.44, 0.4), yaw, rgba([0.18, 0.18, 0.2]));
                    }
                }
                let lamp = a.lerp(b, 0.5);
                g.part(Surface::Glow).boxed(Vec3::new(lamp.x, roof - 0.08, lamp.y), Vec3::new(a.distance(b) * 0.6, 0.05, 0.25), yaw, rgba(mul(palette.lamp, 0.7)));
                g.lamps.extend([0.3, 0.7].map(|t| a.lerp(b, t)).map(|q| Vec3::new(q.x, roof - 0.35, q.y)));
                // A floating pontoon at the tip with a lamp.
                let [long, wide] = nd_sim::ports::FERRY_PONTOON;
                let p = tip + along * long * 0.5;
                g.part(Surface::Metal).boxed(Vec3::new(p.x, WATER_LEVEL + 0.5, p.y), Vec3::new(long, 1.0, wide), along.y.atan2(along.x), rgba(mul(palette.metal_paint(2), 0.8)));
                g.part(Surface::Metal).cylinder(p, 0.08, 0.08, WATER_LEVEL + 1.0, WATER_LEVEL + 5.0, 6, rgba([0.2, 0.2, 0.22]));
                g.part(Surface::Glow).boxed(Vec3::new(p.x, WATER_LEVEL + 5.1, p.y), Vec3::new(0.4, 0.25, 0.4), 0.0, rgba(palette.lamp));
                g.lamps.push(Vec3::new(p.x, WATER_LEVEL + 4.95, p.y));
            }
            // [economy] Pontoons and quays with their boats moored.
            PortKind::MarinaSmall | PortKind::MarinaLarge | PortKind::FishingPortSmall | PortKind::FishingPortLarge => {
                let layout = dock_layout(port, land);
                let top = if floating { WATER_LEVEL + PONTOON_DECK } else { deck };
                for (a, b, w) in &layout.decks {
                    let (a3, b3) = (Vec3::new(a.x, top, a.y), Vec3::new(b.x, top, b.y));
                    if floating {
                        // (A finger runs in under the planks of the pontoon it is hinged to.)
                        let down = Vec3::Y * 0.01;
                        g.part(Surface::Wood).slab(a3 - down, b3 - down, *w, 0.6, rgba(mul(palette.wood, 0.9)));
                    } else {
                        g.part(Surface::Concrete).slab(a3, b3, *w, 0.8, rgba(mul(concrete, 0.95)));
                        // Piles under the quay.
                        let n = (a.distance(*b) / 6.0) as i32;
                        for k in 0..=n {
                            let q = a.lerp(*b, k as f32 / n.max(1) as f32);
                            g.part(Surface::Wood).cylinder(q, DOCK_PILE_R, DOCK_PILE_R, WATER_LEVEL - 3.0, deck - 0.6, 6, rgba(mul(palette.wood, 0.6)));
                        }
                    }
                }
                // A lamp at the pier head.
                let lamp = tip - along * 1.0 + across * (width * 0.5 - 0.4);
                g.part(Surface::Matte).cylinder(lamp, 0.07, 0.07, top, top + 4.0, 6, rgba([0.2, 0.2, 0.22]));
                g.part(Surface::Glow).boxed(Vec3::new(lamp.x, top + 4.1, lamp.y), Vec3::new(0.35, 0.22, 0.35), 0.0, rgba(palette.lamp));
                g.lamps.push(Vec3::new(lamp.x, top + 3.95, lamp.y));
                // [pt-visual] The boats are `moored_boats`', drawn apart.
            }
        }
    }
}

/// Plants that work the water: a hydro plant's arch dam, a tidal plant's
/// turbine caissons and causeway.
fn water_plants(world: &World, palette: &Palette, g: &mut Geometry, concrete: [f32; 3], steel: [f32; 3]) {
    use glam::Vec3;
    let land = &world.landscape;
    // Plants that work the water.
    for (id, b) in world.buildings.iter() {
        let Some(kind) = b.plant else { continue };
        let Some(lot) = world.lots.get(b.lot) else { continue };
        match kind {
            PowerPlantKind::Hydro => {
                // [dams] (H1) The wall the player drew, bank to bank.
                if let Some(wall) = world.dams.wall_of(id) {
                    let span = land.rivers.get(wall.river).map_or(wall.length() * 0.6, |r| r.width);
                    crate::dam::hydro_dam_wall(g, wall, span, lot.center, world.plant_scale(b), &|p| world.ground_height(p), concrete, steel);
                } else if let Some((c, flow, width)) = world.auto_dam(id) {
                    // [plant-groups] A plant from before the wall tool: a
                    // curved arch dam across the river beside it. (None
                    // while a new plant waits for its wall.)
                    crate::dam::hydro_dam(g, c, flow, width, lot.center, world.plant_scale(b), &|p| world.ground_height(p), concrete, steel);
                }
            }
            PowerPlantKind::Tidal => {
                if let Some(shore) = lot.polygon.iter().filter_map(|p| land.nearest_shore(*p, 50.0)).find(|s| s.water.kind == WaterKind::Sea) {
                    // [freight] A turbine caisson per turbine bay and two
                    // more out at the head (five at the nameplate): a bigger
                    // plant runs further out to sea, the caissons the same size.
                    let caissons = PowerPlantKind::turbine_bays(world.plant_scale(b)) + 2;
                    for k in 0..caissons {
                        let p = shore.point + shore.seaward * (12.0 + k as f32 * 11.0);
                        g.part(Surface::Concrete).boxed(Vec3::new(p.x, WATER_LEVEL, p.y), Vec3::new(7.0, 4.0, 7.0), 0.0, rgba(concrete));
                        g.part(Surface::Metal).boxed(Vec3::new(p.x, WATER_LEVEL + 2.8, p.y), Vec3::new(2.0, 1.6, 2.0), 0.0, rgba(mul(palette.metal_paint(3), 0.9)));
                    }
                    let a = shore.point - shore.seaward * 2.0;
                    let b = shore.point + shore.seaward * (16.0 + (caissons - 1) as f32 * 11.0);
                    g.part(Surface::Concrete).slab(Vec3::new(a.x, BANK_HEIGHT + 0.8, a.y), Vec3::new(b.x, BANK_HEIGHT + 0.8, b.y), 3.0, 0.6, rgba(mul(concrete, 0.9)));
                }
            }
            _ => {}
        }
    }
}

/// Vents at the hot spots: crusted rocks round a pale sinter ring.
fn hot_vents(world: &World, palette: &Palette, g: &mut Geometry) {
    let land = &world.landscape;
    // Vents at the hot spots: crusted rocks round a pale sinter ring, on
    // open ground only (the city may have been laid over a hot spot). The
    // steam itself is animated by the renderer.
    for (k, s) in land.hot_spots.iter().enumerate() {
        let mut rng = rng_for(land.params.seed, 900 + k as u64);
        for _ in 0..7 {
            let p = s.pos + Vec2::from_angle(rng.random_range(0.0..6.28)) * rng.random_range(0.0..s.radius * 0.8);
            let size = 0.8 + rng.random::<f32>();
            if !climate::vent_clear(world, p) {
                continue;
            }
            let y = world.ground_height(p);
            rock_world(g, &mut rng, p, y - 0.1, size, mul(palette.stone, 0.7));
            g.part(Surface::Stone).ground_polygon(&ngon(p.x, p.y, size * 2.2, 9, 0.0), y + 0.06, rgba([0.62, 0.58, 0.46]));
        }
    }
}

#[cfg(test)]
mod sweep_visual_tests {
    use super::*;

    /// [sweep-visual] A cutting wall along one arm of a junction is not
    /// stood on the next arm: `on_other_way` sees that arm's lanes and
    /// pavements, and nothing past them.
    #[test]
    fn cutting_walls_keep_off_the_other_arms() {
        let mut roads = nd_sim::roads::RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-100.0, 0.0), Vec2::new(100.0, 0.0)], 1, 1);
        roads.add_polyline(&[Vec2::new(0.0, -100.0), Vec2::new(0.0, 100.0)], 1, 1);
        let along_x = roads.alive_segments().find(|(sid, _)| {
            let (a, b) = roads.segment_points(*sid);
            (a.y - b.y).abs() < 0.1 && a.x.max(b.x) > 50.0
        });
        let (sid, s) = along_x.expect("an east piece");
        let off = s.half_width() + nd_sim::zoning::SIDEWALK + 3.4;
        // Its wall line close to the junction crosses the north-south street.
        assert!(on_other_way(&roads, sid, Vec2::new(1.0, off)));
        // Further along it is clear.
        assert!(!on_other_way(&roads, sid, Vec2::new(40.0, off)));
    }
}

/// Test support for the orientation checks: the vertical faces of `m`
/// standing `height` tall (one kind of box in a mix), as (horizontal
/// normal, horizontal width). A box turned the wrong way round has its
/// long faces where its short ones should be.
#[cfg(test)]
pub(crate) fn upright_faces(m: &crate::mesh::MeshData, height: f32) -> Vec<(Vec2, f32)> {
    let mut out = Vec::new();
    for t in m.indices.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|i| glam::Vec3::from(m.positions[i as usize]));
        let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
        if n.y.abs() > 0.05 || n == glam::Vec3::ZERO {
            continue;
        }
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        if ((hi - lo) - height).abs() > 0.01 {
            continue;
        }
        let along = Vec2::new(-n.z, n.x);
        let (a, b) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
            let s = Vec2::new(p.x, p.z).dot(along);
            (a.min(s), b.max(s))
        });
        out.push((Vec2::new(n.x, n.z), b - a));
    }
    out
}

/// Every face of `faces` whose normal runs along `dir` is `want` wide
/// (within 5 cm): the box lies the right way round on the way.
#[cfg(test)]
pub(crate) fn faces_along_are(faces: &[(Vec2, f32)], dir: Vec2, want: f32) -> Result<(), String> {
    let hits: Vec<f32> = faces.iter().filter(|(n, _)| n.dot(dir).abs() > 0.95).map(|(_, w)| *w).collect();
    if hits.is_empty() {
        return Err("no faces along the way".into());
    }
    match hits.iter().find(|w| (**w - want).abs() > 0.05) {
        Some(w) => Err(format!("a face square to the way is {w:.2} m wide, not {want:.2}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod orientation_tests {
    use super::*;

    /// Review #4: every box on a way at 45 degrees lies along or across it
    /// as drawn on an axis-aligned one. `boxed` turns local +x to (cos yaw,
    /// sin yaw); the terrain works passed -yaw and turned each by twice
    /// the way's angle, so a crosshead ran along the deck.
    #[test]
    fn works_on_a_45_degree_way_face_the_way() {
        let c = [0.6, 0.6, 0.6];
        for deg in [45.0f32, 30.0, 0.0, 135.0] {
            let dir = Vec2::new(deg.to_radians().cos(), deg.to_radians().sin());
            let hw = 6.0;
            // A pillar: its crosshead lies across the deck.
            let mut g = Geometry::default();
            let column = Column { at: Vec2::new(40.0, -30.0), dir, top: 10.0, foot: 0.0, hw };
            column.draw(&mut g, column.arms(), true, c);
            faces_along_are(&upright_faces(g.get(Surface::Concrete), 0.7), dir, hw * 1.7).map_err(|e| format!("pillar at {deg}: {e}")).unwrap();
            // A raised footpath's deck, on the columns under a span.
            let mut g = Geometry::default();
            let a = Vec2::new(-20.0, 15.0);
            deck_run(&mut g, &[a, a + dir * 60.0], &[12.0; 2], false, hw, &VIADUCT_DECK, &unbroken, c, c);
            span_columns(a, a + dir * 60.0, &|_| 12.0, hw, &|_| 0.0).for_each(|column| column.draw(&mut g, column.arms(), false, c));
            faces_along_are(&upright_faces(g.get(Surface::Concrete), 0.7), dir, hw * 1.7).map_err(|e| format!("viaduct at {deg}: {e}")).unwrap();
            // A bridge abutment's seat spans the deck's width.
            let mut g = Geometry::default();
            abutment(&mut g, Vec2::new(5.0, 5.0), dir, 8.0, hw, 0.0, &|_| None, c);
            faces_along_are(&upright_faces(g.get(Surface::Concrete), 7.6), dir, hw * 2.0 + 0.8).map_err(|e| format!("abutment at {deg}: {e}")).unwrap();
            // A tunnel portal's coping runs along the headwall's top.
            let mut g = Geometry::default();
            let col = [0.5, 0.5, 0.5, 1.0];
            portal_arch(&mut g, Vec2::new(-7.0, 3.0), dir, 0.0, 5.0, 12.0, col, col, col);
            faces_along_are(&upright_faces(g.get(Surface::Concrete), 0.4), dir, (5.0 + 0.2 + 1.6) * 2.0 + 0.4).map_err(|e| format!("portal at {deg}: {e}")).unwrap();
        }
    }

    /// [r45-raised] The walls beside a bridge's end stop under the paving of a
    /// street that falls away beside it.
    #[test]
    fn a_bridges_end_walls_stay_under_the_street_beside_them() {
        let top = |street: &dyn Fn(Vec2) -> Option<f32>| {
            let mut g = Geometry::default();
            abutment(&mut g, Vec2::ZERO, Vec2::X, 8.0, 6.0, 0.0, street, [0.6; 3]);
            g.get(Surface::Concrete).positions.iter().filter(|p| p[2] > 6.0 && p[0] < -0.7).map(|p| p[1]).fold(f32::MIN, f32::max)
        };
        assert!((top(&|_| None) - 7.9).abs() < 0.01, "up to the road by themselves");
        assert!((top(&|p| (p.x > -5.0).then_some(5.0)) - 4.85).abs() < 0.01, "under the street over them");
        assert!(top(&|_| Some(-3.0)) < -1.0, "none where the street lies below their foot");
    }

    /// [r45-raised] Lanes that pass close under a deck: the crosshead of its
    /// column ends beside them, a column that would stand in them is left out,
    /// and lanes well below or at the deck's own height change nothing.
    #[test]
    fn a_column_keeps_off_the_lanes_beside_it() {
        let (at, dir) = (Vec2::new(12.0, -7.0), Vec2::from_angle(0.6));
        let c = Column { at, dir, top: 10.0, foot: 0.0, hw: 7.0 };
        // How far it reaches to the left and to the right, by its height.
        let drawn = |lanes: &dyn Fn(Vec2, f32, f32) -> bool| {
            let mut g = Geometry::default();
            stand(&mut g, &c, true, lanes, &|_| None, [0.6; 3]);
            let side = |up: std::ops::Range<f32>| g.get(Surface::Concrete).positions.iter().filter(|p| up.contains(&p[1])).map(|p| (Vec2::new(p[0], p[2]) - at).dot(dir.perp())).fold((0.0f32, 0.0f32), |(l, r), x| (l.min(x), r.max(x)));
            [side(9.0..10.1), side(-0.1..9.0)]
        };
        // A street at height `z` from `from` to the right of the way on.
        let street = |z: f32, from: f32| move |p: Vec2, lo: f32, hi: f32| (p - at).dot(dir.perp()) > from && (lo..hi).contains(&z);
        let [(l, r), _] = drawn(&|_, _, _| false);
        assert!((l + 5.95).abs() < 0.01 && (r - 5.95).abs() < 0.01, "the whole crosshead: {l} to {r}");
        assert_eq!(drawn(&street(4.0, 3.0))[0], (l, r), "over lanes with room for a truck");
        assert_eq!(drawn(&street(11.2, 3.0))[0], (l, r), "beside lanes at the deck's own height");
        for z in [7.5, 9.0, 9.9] {
            let [(left, right), foot] = drawn(&street(z, 3.0));
            assert!((left - l).abs() < 0.01 && (2.7..=3.0).contains(&right), "lanes at {z} from 3 m on: {left} to {right}");
            assert!(foot.1 > 1.0, "the column still stands");
        }
        assert_eq!(drawn(&street(8.0, -20.0)), [(0.0, 0.0); 2], "no column in the lanes themselves");
    }

    /// [r46-parks] In a park a column stands on the park's own ground, higher or
    /// lower than the city's, with paving around its foot.
    #[test]
    fn a_column_in_a_park_stands_on_its_lawn() {
        let c = Column { at: Vec2::ZERO, dir: Vec2::X, top: 10.0, foot: 0.0, hw: 7.0 };
        for lawn in [None, Some(-2.0f32), Some(1.5)] {
            let mut g = Geometry::default();
            stand(&mut g, &c, false, &|_, _, _| false, &|_| lawn, [0.6; 3]);
            let foot = g.get(Surface::Concrete).positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            assert!((foot - lawn.unwrap_or(0.0)).abs() < 0.1, "on {lawn:?}: from {foot}");
            assert_eq!(g.get(Surface::Paving).positions.is_empty(), lawn.is_none());
        }
    }

    /// Review §1.5: clearing ground (a road through it) drops the scatter
    /// there and leaves every other piece where it was; at the cap at most
    /// as many others come in as were cleared.
    #[test]
    fn clearing_a_cell_changes_only_that_cell() {
        // Wide enough for the cap to bite.
        let cfg = TerrainConfig { half_size: 3200.0, ..TerrainConfig::default() };
        let growth = 1.0;
        let all = scatter_cells(&cfg, 9, growth, &|_| true);
        assert!(all.len() >= (3500.0 * growth) as usize, "the cap is in play: {}", all.len());
        let hole = |p: Vec2| p.distance(Vec2::new(300.0, -200.0)) > 120.0;
        let some = scatter_cells(&cfg, 9, growth, &hole);
        let spot = |(i, j): (i32, i32)| scatter_spot(&cfg, &mut scatter_rng(9, i, j), i, j);
        let cleared = all.iter().filter(|c| !hole(spot(**c))).count();
        assert!(cleared > 0);
        for c in &all {
            assert!(!hole(spot(*c)) || some.contains(c), "cell {c:?} outside the cleared ground went");
        }
        let new = some.iter().filter(|c| !all.contains(c)).count();
        assert!(new <= cleared, "{new} cells came in for {cleared} cleared");
    }
}

#[cfg(test)]
mod street_viaduct_tests {
    use super::*;
    use nd_sim::roads::RoadKind;
    use nd_sim::{Gesture, WorldConfig};

    /// [r44-bends] A ramp that starts at a bend ends its deck on the miter
    /// there, as the street's own edges do. Square to the node, the deck's
    /// inner corner stood up through the lane that turns onto it.
    #[test]
    fn a_ramp_from_a_bend_leaves_the_lane_that_turns_onto_it_clear() {
        for turn in [80.0f32, -60.0, 120.0] {
            let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
            w.economy.treasury = 1.0e8;
            let on = Vec2::from_angle(turn.to_radians());
            let points = vec![Vec2::new(-160.0, 0.0), Vec2::ZERO, on * 90.0, on * 180.0];
            w.add_gesture(Gesture::Road { points, lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: vec![0.0, 0.0, 9.0, 9.0], car_only: None });
            w.try_implement().expect("implemented");
            let bend = w.roads.node(w.roads.node_near(Vec2::ZERO, 1.0).expect("the bend's node"));
            assert_eq!(bend.segments.iter().filter(|&&s| w.roads.segment(s).viaduct).count(), 1, "the ramp starts at the bend");
            let over = crate::terrain::deck_over_street_samples(&w, &[(Vec2::ZERO, 200.0)]);
            assert!(over.is_empty(), "{turn} deg: {} points of the lanes under the deck, e.g. {:?}", over.len(), &over[..over.len().min(4)]);
            // And right under the asphalt it carries all of the ramp, from the
            // bend on.
            let (streets, decks) = [crate::terrain::junction_look::drawn_streets(&w), crate::terrain::raised_ways(&w)].map(|g| crate::terrain::StreetTops::new(&g)).into();
            let side = w.roads.segment(bend.segments[0]).half_width() - 0.5;
            let inner = side * (turn.to_radians() * 0.5).tan().abs();
            for (along, side) in [(1.0, 0.0), (inner + 1.0, side), (inner + 1.0, -side), (40.0, side), (40.0, -side)] {
                let p = on * along + on.perp() * side;
                let (street, deck): (Vec<f32>, Vec<f32>) = (streets.over(p).collect(), decks.over(p).collect());
                assert!(street.iter().any(|s| deck.iter().any(|d| (0.0..0.5).contains(&(s - d)))), "{turn} deg, {along} m up the ramp, {side} m beside its middle: street {street:?}, deck {deck:?}");
            }
        }
    }

    /// [r45-crowd] A raised path comes down to the sidewalk of the street it
    /// ends at: its steps go down as far as its deck, nothing hangs over the
    /// sidewalk or the street, and whoever walks or rides there has their
    /// feet on what is drawn. (Its height fell evenly to the middle of the
    /// street. The deck ended at the sidewalk, the steps in the air over it,
    /// and people came down to the street four meters over it.)
    #[test]
    fn a_raised_path_comes_down_to_the_sidewalk_with_its_steps_and_its_people() {
        use nd_sim::citizens::TravelMode;
        for (up, lanes) in [(14.0f32, 1), (5.0, 2)] {
            let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
            w.economy.treasury = 1.0e8;
            let mut lay = |points: Vec<Vec2>, lanes: u8, kind: RoadKind, elevation: Vec<f32>| {
                w.add_gesture(Gesture::Road { points, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation, car_only: None });
            };
            lay(vec![Vec2::new(-150.0, 0.0), Vec2::new(150.0, 0.0)], lanes, RoadKind::Street, Vec::new());
            lay(vec![Vec2::ZERO, Vec2::new(0.0, 45.0), Vec2::new(0.0, 160.0)], 0, RoadKind::Path, vec![0.0, up, up]);
            w.try_implement().expect("implemented");
            let mut decks = Geometry::default();
            viaducts(&w, &mut decks, [0.6; 3], [0.4; 3]);
            let tops: [_; 2] = [crate::terrain::junction_look::drawn_streets(&w), decks].map(|g| crate::terrain::StreetTops::new(&g));
            let drawn = |p: Vec2| -> Vec<f32> { tops.iter().flat_map(|t| t.over(p).collect::<Vec<_>>()).collect() };
            let half = w.roads.nearest_street(Vec2::new(0.0, 0.0)).map(|x| w.roads.segment(x.0).half_width()).expect("the street");
            let foot = half + nd_sim::zoning::SIDEWALK * 0.5;
            for k in 0..(foot / 0.25) as usize {
                let p = Vec2::new(0.4, k as f32 * 0.25);
                let highest = drawn(p).into_iter().fold(f32::MIN, f32::max);
                assert!(highest < 0.3, "{up} m up: something {highest:.2} m over the street {:.2} m from its middle", p.y);
            }
            // (A rider keeps 0.75 m from its middle.)
            let ride = [150.0, 0.0].map(|y| Vec2::new(0.75, y)).to_vec();
            let on_foot = w.walk.route(Vec2::new(0.0, 150.0), Vec2::new(40.0, half + 2.0)).expect("a walk down it").0;
            for (mode, path) in [(TravelMode::Walk, on_foot), (TravelMode::Bike, ride)] {
                let mut looked = 0;
                for (leg, ends) in path.windows(2).enumerate().map(|(i, e)| (i + 1, e)) {
                    let n = (ends[0].distance(ends[1]) / 0.2).ceil() as usize;
                    for p in (0..=n).map(|i| ends[0].lerp(ends[1], i as f32 / n.max(1) as f32)).filter(|p| p.x.abs() < 1.5 && p.y < 60.0) {
                        let f = w.footing_on(mode, &path, leg, p);
                        let feet = f.height().unwrap_or(w.ground_height(p) + f.top);
                        let off = drawn(p).into_iter().map(|z| feet - z).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(f32::INFINITY);
                        // (Between two of the steps drawn, at most.)
                        assert!(off.abs() < 0.3, "{up} m up, {mode:?}: feet {off:+.2} m off what is drawn at {p}");
                        looked += 1;
                    }
                }
                assert!(looked > 150, "{looked} places looked at");
            }
        }
    }

    /// [r4-flags-look] (flag day 3 at (974,417)) A raised avenue turning a
    /// corner is one deck: its parapet rails keep to the deck's edges round
    /// the bend. Drawn a piece at a time, the inner rail of each piece ran on
    /// to the node, across the other piece's carriageway (about a metre off
    /// its centreline at an 80 degree bend).
    #[test]
    fn a_raised_avenue_round_a_bend_keeps_its_rails_off_the_road() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        w.economy.treasury = 1.0e8;
        let bend = Vec2::new(0.0, 0.0);
        let a = Vec2::new(-160.0, 0.0);
        let turn = 80f32.to_radians();
        let b = bend + Vec2::new(turn.cos(), turn.sin()) * 160.0;
        let pts = vec![a, Vec2::new(-80.0, 0.0), bend, bend + (b - bend) * 0.5, b];
        w.add_gesture(Gesture::Road { points: pts.clone(), lanes_fwd: 2, lanes_bwd: 2, curved: false, kind: RoadKind::Street, elevation: vec![0.0, 9.0, 9.0, 9.0, 0.0], car_only: None });
        w.try_implement().expect("implemented");
        let node = w.roads.node_near(bend, 1.0).expect("the bend's node");
        let raised: Vec<_> = w.roads.node(node).segments.iter().copied().filter(|&s| w.roads.segment(s).alive && w.roads.segment(s).viaduct).collect();
        assert_eq!(raised.len(), 2, "the bend is on the deck");
        let road_hw = w.roads.segment(raised[0]).half_width();
        let g = crate::terrain::raised_ways(&w);
        let legs = [(Vec2::new(-80.0, 0.0), bend), (bend, bend + (b - bend) * 0.5)];
        let rails = g.get(Surface::Matte);
        assert!(!rails.positions.is_empty(), "the deck has rails");
        for p in &rails.positions {
            let q = Vec2::new(p[0], p[2]);
            if q.distance(bend) > 40.0 {
                continue;
            }
            for &(s, e) in &legs {
                let (_, on) = nd_sim::roads::project_on_segment(q, s, e);
                assert!(on.distance(q) > road_hw - 0.3, "a rail at {q:?} stands {:.2} m from a leg's centreline (carriageway half {road_hw:.2})", on.distance(q));
            }
        }
    }
}

#[cfg(test)]
mod hillground_tests {
    use super::*;
    use glam::Vec3;
    use nd_sim::landscape::Hold;
    use nd_sim::roads::RoadKind;
    use nd_sim::{Gesture, WorldConfig};

    fn dist_to_tri(p: Vec3, t: &[Vec3; 3]) -> f32 {
        // Distance to the triangle's plane if `p` projects inside it, else
        // to its nearest edge.
        let (a, b, c) = (t[0], t[1], t[2]);
        let n = (b - a).cross(c - a);
        let len = n.length();
        if len < 1e-6 {
            return f32::MAX;
        }
        let n = n / len;
        let d = (p - a).dot(n);
        let q = p - n * d;
        let inside = [(a, b), (b, c), (c, a)].iter().all(|&(u, v)| (v - u).cross(q - u).dot(n) >= -1e-4);
        if inside {
            return d.abs();
        }
        [(a, b), (b, c), (c, a)]
            .iter()
            .map(|&(u, v)| {
                let e = v - u;
                let s = ((p - u).dot(e) / e.length_squared().max(1e-9)).clamp(0.0, 1.0);
                (u + e * s).distance(p)
            })
            .fold(f32::MAX, f32::min)
    }

    /// [r45-raised] What another way's paving covers is what is drawn of it:
    /// with half a meter more on either side, the wall that closes the land's
    /// edge was left out there, and one saw under the land between the stairs
    /// of two footpaths that leave a corner side by side.
    #[test]
    fn another_ways_paving_ends_where_it_is_drawn_to() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
        w.economy.treasury = 1.0e8;
        let ways = [(0.0f32, 1, RoadKind::Street), (120.0, 2, RoadKind::Street), (-120.0, 0, RoadKind::Path)];
        for (y, lanes, kind) in ways {
            w.add_gesture(Gesture::Road { points: vec![Vec2::new(-150.0, y), Vec2::new(150.0, y)], lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation: Vec::new(), car_only: None });
        }
        w.try_implement().expect("implemented");
        let drawn = crate::terrain::StreetTops::new(&crate::terrain::junction_look::drawn_streets(&w));
        for (y, side) in ways.iter().flat_map(|w| [(w.0, -1.0f32), (w.0, 1.0)]) {
            // How far out from its middle something lies there.
            let reach = |there: &dyn Fn(Vec2) -> bool| (0..400).map(|k| k as f32 * 0.05).take_while(|d| there(Vec2::new(37.0, y + side * d))).last().unwrap_or(0.0);
            let (seen, said) = (reach(&|p| drawn.over(p).next().is_some()), reach(&|p| other_way_surface(&w, nd_sim::roads::SegmentId(u32::MAX), &[], p).is_some()));
            assert!(seen > 1.0 && (-0.1..0.15).contains(&(said - seen)), "the way at y {y}, side {side}: drawn {seen} m out, taken for {said}");
        }
        // And past the end of each.
        for (y, ..) in ways {
            let reach = |there: &dyn Fn(Vec2) -> bool| (0..400).map(|k| k as f32 * 0.05).take_while(|d| there(Vec2::new(145.0 + d, y + 0.3))).last().unwrap_or(0.0);
            let (seen, said) = (reach(&|p| drawn.over(p).next().is_some()), reach(&|p| other_way_surface(&w, nd_sim::roads::SegmentId(u32::MAX), &[], p).is_some()));
            assert!(seen > 4.0 && (-0.1..0.7).contains(&(said - seen)), "the end of the way at y {y}: drawn {seen} m along, taken for {said}");
        }
    }

    /// [r19-hillground] (W2, PF8) Wherever the ground mesh is cut out for a
    /// way in a bench on a hillside, the gap between the way's verge and
    /// the cut edge of the drawn ground is closed by a wall or a skirt:
    /// nowhere along the cut can one see under the ground. The verges stood
    /// as pale sheets over the slope (W2) and capped walls left the hill
    /// open over their coping (PF8).
    #[test]
    fn a_benchs_cut_in_the_ground_is_closed_all_round() {
        let mut w = World::new(WorldConfig { landscape: nd_sim::landscape::LandscapeParams { relief: 1.0, ..nd_sim::landscape::LandscapeParams::default() }, ..WorldConfig::default() });
        w.economy.treasury = 1.0e9;
        // Across the hills every way, so somewhere they climb across a slope.
        let ways = [
            (Vec2::new(-650.0, 300.0), Vec2::new(650.0, 420.0), RoadKind::Street),
            (Vec2::new(-650.0, -380.0), Vec2::new(650.0, -260.0), RoadKind::Path),
            (Vec2::new(-420.0, -650.0), Vec2::new(-300.0, 650.0), RoadKind::Street),
            (Vec2::new(380.0, -650.0), Vec2::new(500.0, 650.0), RoadKind::Path),
        ];
        for (a, b, kind) in ways {
            let lanes = if kind == RoadKind::Path { 0 } else { 1 };
            let pts: Vec<Vec2> = (0..=6).map(|k| a.lerp(b, k as f32 / 6.0) + Vec2::new(0.0, if k % 2 == 1 { 40.0 } else { 0.0 })).collect();
            w.add_gesture(Gesture::Road { points: pts, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind, elevation: Vec::new(), car_only: None });
        }
        w.implement();
        let c = [0.6; 3];
        let mut g = Geometry::default();
        tunnel_works(&w, &crate::lot_ground::TerrainProbe::new(&w), &mut g, c, c);
        bench_verges(&w, &crate::lot_ground::TerrainProbe::new(&w), &mut g, c);
        let tris: Vec<[Vec3; 3]> = g.iter().flat_map(|(_, m)| m.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]))).collect::<Vec<_>>()).collect();
        let mut bins: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for (k, t) in tris.iter().enumerate() {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]) - Vec3::splat(0.3), t[0].max(t[1]).max(t[2]) + Vec3::splat(0.3));
            for j in (lo.z / 4.0).floor() as i32..=(hi.z / 4.0).floor() as i32 {
                for i in (lo.x / 4.0).floor() as i32..=(hi.x / 4.0).floor() as i32 {
                    bins.entry((i, j)).or_default().push(k);
                }
            }
        }
        let covered = |q: Vec3| bins.get(&((q.x / 4.0).floor() as i32, (q.z / 4.0).floor() as i32)).is_some_and(|v| v.iter().any(|&k| dist_to_tri(q, &tris[k]) < 0.2));
        let probe = crate::lot_ground::TerrainProbe::new(&w);
        let benches = crate::holes::HoleSet::new(crate::holes::bench_holes(&w));
        let shore = crate::holes::HoleSet::new(crate::water_edge::water_holes(&crate::lot_ground::TerrainProbe::new(&w)));
        let lots = crate::holes::HoleSet::new(crate::lot_ground::lot_holes(&w, &crate::lot_ground::TerrainProbe::new(&w)));
        let roads = &w.roads;
        let bench: Vec<bool> = (0..roads.segments.len())
            .map(|k| {
                let sid = nd_sim::roads::SegmentId(k as u32);
                roads.segment(sid).alive && nd_sim::landscape::earthwork_hold(&w.landscape, roads, &w.road_z, &w.road_inner, sid) == Some(Hold::Bench)
            })
            .collect();
        // What another way's own paving covers. (Not `other_way_surface`, whose
        // reach is part of what this looks at: [r45-raised] a half meter beside
        // the paving counted too, and where a footpath meets a street on a
        // hillside the edge beside both stood open.)
        let paved = |sid: nd_sim::roads::SegmentId, q: Vec2, under: f32| {
            roads.segments_in_box(q - Vec2::splat(25.0), q + Vec2::splat(25.0)).any(|o| {
                let os = roads.segment(o);
                let (oa, ob) = roads.segment_points(o);
                let (t, on) = nd_sim::roads::project_on_segment(q, oa, ob);
                let wide = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.6 };
                o != sid && !os.tunnel && !(bench[o.0 as usize] && carries_on(roads, sid, o)) && on.distance(q) < wide && w.road_height(o, t) < under
            })
        };
        let (mut seen, mut gapped, mut open) = (0, 0, Vec::new());
        for (sid, seg) in roads.alive_segments() {
            if nd_sim::landscape::earthwork_hold(&w.landscape, roads, &w.road_z, &w.road_inner, sid) != Some(Hold::Bench) {
                continue;
            }
            seen += 1;
            let (a, b) = roads.segment_points(sid);
            let len = a.distance(b);
            let d = (b - a) / len;
            let side = Vec2::new(-d.y, d.x);
            let (face, _) = nd_sim::landscape::held_band(seg, Hold::Bench);
            let n = (len / 0.5).ceil() as usize;
            for k in 0..=n {
                let t = k as f32 / n as f32;
                let rr = w.road_height(sid, t);
                for sgn in [-1.0f32, 1.0] {
                    let o = side * sgn;
                    let p = a.lerp(b, t) + o * face;
                    // The verge as drawn (dropped to a lower way it reaches over).
                    let r = bench_verge_height(&w, &bench, sid, p, rr);
                    // Within a meter of ground beyond that is another's, or
                    // half a meter (one piece of the edge) of a way's paving
                    // at or under the verge ([r19-hillground]: under a way
                    // above it the skirt closes).
                    let left_out = (-2..=2).any(|s: i32| {
                        let q = p + d * (s as f32 * 0.5) + o * 0.1;
                        benches.contains(q) || shore.contains(q) || lots.contains(q) || s.abs() < 2 && paved(sid, q, r + 0.5)
                    });
                    if left_out {
                        continue;
                    }
                    let m = probe.height(p);
                    if (m - r).abs() <= 0.15 {
                        continue;
                    }
                    gapped += 1;
                    let (lo, hi) = (r.min(m), r.max(m));
                    let mut y = lo + 0.1;
                    while y < hi - 0.1 {
                        let q = Vec3::new(p.x, y, p.y);
                        if !covered(q) {
                            open.push((p, y, m - r));
                            break;
                        }
                        y += 0.25;
                    }
                }
            }
        }
        assert!(seen > 0, "no way lies in a bench: the test needs a hillside");
        assert!(gapped > 0, "no cut edge stands off the drawn ground: the test checks nothing");
        assert!(open.is_empty(), "{} of {gapped} cut-edge points open under the ground, e.g. {:?}", open.len(), &open[..open.len().min(5)]);
    }
}

