//! [r19-hillground] (W2, PF8) Where the ground mesh has a hole cut for a way
//! in a bench on a hillside (`holes::bench_holes`), is the gap between the
//! way's verge and the cut edge of the ground closed by a wall? And the
//! undercroft bays near a point: how far their flat floor stands off the
//! drawn ground under its corners. Not part of the game.
//!
//! `cargo run --profile fast -p nd_procgen --example hillground_probe -- <save.ron> [x y radius]`
//!
//! For every bench way (within the radius, or all of them), along both cut
//! edges (`held_band(..).0` from the centre line) every 0.5 m: the road's
//! height there against the drawn ground's (`TerrainProbe`) at the edge;
//! where they differ by more than 0.1 m the gap between them is sampled
//! every 0.25 m up and counted open where no triangle of the works
//! (`tunnel_works` walls, `bench_verges`) lies within 0.2 m of the point.
//! The verge is taken as drawn (`terrain::bench_verge_height`: dropped to a
//! lower way it reaches over); open edge is split by what lies beyond it.
//! Edges beside a cut-out lot are checked from the verge to the lot's floor
//! against the works plus the lot's own floor and sides. `ND_PROBE_WHY=1`
//! lists the open columns.
use glam::{Vec2, Vec3};
use nd_procgen::lot_ground::TerrainProbe;
use nd_procgen::surface::Geometry;
use nd_sim::landscape::Hold;
use nd_sim::World;
use std::collections::HashMap;

fn closest_on_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

struct Tris {
    tris: Vec<[Vec3; 3]>,
    bins: HashMap<(i32, i32), Vec<u32>>,
}

const BIN: f32 = 4.0;

impl Tris {
    fn new(g: &Geometry) -> Self {
        let mut tris = Vec::new();
        for (_, m) in g.iter() {
            for t in m.indices.chunks_exact(3) {
                tris.push([0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize])));
            }
        }
        let mut bins: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (k, t) in tris.iter().enumerate() {
            let lo = t[0].min(t[1]).min(t[2]);
            let hi = t[0].max(t[1]).max(t[2]);
            for j in (lo.z / BIN).floor() as i32..=(hi.z / BIN).floor() as i32 {
                for i in (lo.x / BIN).floor() as i32..=(hi.x / BIN).floor() as i32 {
                    bins.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        Self { tris, bins }
    }

    fn near(&self, p: Vec3, tol: f32) -> bool {
        let key = ((p.x / BIN).floor() as i32, (p.z / BIN).floor() as i32);
        self.bins.get(&key).is_some_and(|v| {
            v.iter().any(|&k| {
                let t = &self.tris[k as usize];
                closest_on_tri(p, t[0], t[1], t[2]).distance(p) < tol
            })
        })
    }
}

/// The floor of the lot at `p` (its pad, or its step's), if on one.
fn lot_floor_at(w: &World, p: Vec2) -> Option<f32> {
    let id = w.parcels.at(p).and_then(|i| w.parcels.parcels.get(i)).and_then(|q| q.lot)?;
    let (pad, step) = nd_procgen::lot_ground::lot_floor(w, id)?;
    Some(step.map_or(pad, |s| s.pad_at(p, pad)))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let area: Option<(Vec2, f32)> = (args.len() >= 5).then(|| {
        let f: Vec<f32> = args[2..5].iter().map(|s| s.parse().unwrap()).collect();
        (Vec2::new(f[0], f[1]), f[2])
    });
    let within = |p: Vec2| area.is_none_or(|(c, r)| p.distance(c) <= r);
    let pal = nd_procgen::palette::Palette::default();
    let concrete = nd_procgen::color::mul(pal.concrete(0), 0.85);
    let steel = nd_procgen::color::mul(pal.steel, 0.8);
    let mut g = Geometry::default();
    nd_procgen::terrain::tunnel_works(&w, &nd_procgen::lot_ground::TerrainProbe::new(&w), &mut g, concrete, steel);
    let walls = g.triangle_count();
    let t0 = std::time::Instant::now();
    nd_procgen::terrain::bench_verges(&w, &nd_procgen::lot_ground::TerrainProbe::new(&w), &mut g, concrete);
    let verge_ms = t0.elapsed().as_secs_f32() * 1000.0;
    // The verge alone: two quads a side every 2 m or less of each bench.
    let verge_only: usize = w
        .roads
        .alive_segments()
        .filter(|(sid, _)| nd_sim::landscape::earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, *sid) == Some(Hold::Bench))
        .map(|(sid, _)| {
            let (a, b) = w.roads.segment_points(sid);
            let len = a.distance(b);
            if len < 0.5 { 0 } else { 4 * (len / 2.0).ceil().max(1.0) as usize }
        })
        .sum();
    println!("works triangles: walls {walls}, verges {verge_only}, skirts {} (bench_verges {verge_ms:.0} ms)", g.triangle_count() - walls - verge_only);
    let tris = Tris::new(&g);
    // [r19-hillground] The cut-out lots' own floors and sides with the
    // works, for the edges beside a cut-out lot.
    let (floors, sides) = nd_procgen::lot_ground::lot_ground(&w, &pal);
    let mut all = Geometry::default();
    all.append(&g);
    all.part(nd_procgen::surface::Surface::Dirt).append(&floors);
    all.part(nd_procgen::surface::Surface::Concrete).append(&sides);
    let tris_lots = Tris::new(&all);
    let lot_cut = nd_procgen::holes::HoleSet::new(nd_procgen::lot_ground::lot_holes(&w, &nd_procgen::lot_ground::TerrainProbe::new(&w)));
    let bench_flags: Vec<bool> = (0..w.roads.segments.len())
        .map(|k| {
            let sid = nd_sim::roads::SegmentId(k as u32);
            w.roads.segment(sid).alive && nd_sim::landscape::earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, sid) == Some(Hold::Bench)
        })
        .collect();
    let (mut lot_edge, mut lot_gap, mut lot_open, mut lot_area) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut open_by: HashMap<&'static str, f32> = HashMap::new();
    let probe = TerrainProbe::new(&w);
    // Every hole but the benches': an edge running into a lot's hole or the
    // shore's has no ground to meet.
    let mut others = nd_procgen::lot_ground::lot_holes(&w, &nd_procgen::lot_ground::TerrainProbe::new(&w));
    others.extend(nd_procgen::water_edge::water_holes(&nd_procgen::lot_ground::TerrainProbe::new(&w)));
    let others = nd_procgen::holes::HoleSet::new(others);
    let benches = nd_procgen::holes::HoleSet::new(nd_procgen::holes::bench_holes(&w));
    let roads = &w.roads;
    let (mut edge_m, mut gap_m, mut open_m, mut open_area, mut worst) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, (0.0f32, Vec2::ZERO, 0u32));
    let (mut above, mut below) = (0.0f32, 0.0f32);
    for (sid, seg) in roads.alive_segments() {
        if nd_sim::landscape::earthwork_hold(&w.landscape, roads, &w.road_z, &w.road_inner, sid) != Some(Hold::Bench) {
            continue;
        }
        let (a, b) = roads.segment_points(sid);
        if !within(a.lerp(b, 0.5)) {
            continue;
        }
        let len = a.distance(b);
        if len < 0.5 {
            continue;
        }
        let d = (b - a) / len;
        let side = Vec2::new(-d.y, d.x);
        let (face, _) = nd_sim::landscape::held_band(seg, Hold::Bench);
        let n = (len / 0.5).ceil() as usize;
        let (mut seg_open, mut seg_gap) = (0.0f32, 0.0f32);
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let rr = w.road_height(sid, t);
            for sgn in [-1.0f32, 1.0] {
                let p = a.lerp(b, t) + side * sgn * face;
                let outside = p + side * sgn * 0.05;
                // The verge as drawn there (dropped to a lower way it
                // reaches over).
                let r = nd_procgen::terrain::bench_verge_height(&w, &bench_flags, sid, p, rr) + 0.03;
                // Beside a cut-out lot: its floor (or the drawn ground,
                // whichever is further) against the verge, closed by the
                // works or the lot's own floor and sides.
                if lot_cut.contains(outside) && !benches.contains(outside) {
                    lot_edge += 0.5;
                    let m = lot_floor_at(&w, outside).unwrap_or_else(|| probe.height(p));
                    if (m - r).abs() > 0.1 {
                        lot_gap += 0.5;
                        let (lo, hi) = (r.min(m), r.max(m));
                        let mut open = 0u32;
                        let mut y = lo + 0.05;
                        while y < hi - 0.05 {
                            if !tris_lots.near(Vec3::new(p.x, y, p.y), 0.25) {
                                open += 1;
                            }
                            y += 0.25;
                        }
                        if open > 0 {
                            lot_open += 0.5;
                            lot_area += open as f32 * 0.125;
                            if std::env::var_os("ND_PROBE_WHY").is_some() && open >= 4 {
                                println!("  lot edge open {:.2} m at ({:.1},{:.1}) seg {:?} verge {:.1} floor {:.1}", open as f32 * 0.25, p.x, p.y, sid, r, m);
                            }
                        }
                    }
                }
                // The ground beyond the edge is there to meet (not in
                // another hole, nor under another bench's own cut).
                if others.contains(outside) || benches.contains(outside) {
                    continue;
                }
                edge_m += 0.5;
                let m = probe.height(p);
                if (m - r).abs() <= 0.1 {
                    continue;
                }
                gap_m += 0.5;
                seg_gap += 0.5;
                let (lo, hi) = (r.min(m), r.max(m));
                let mut open = 0u32;
                let mut y = lo + 0.05;
                while y < hi - 0.05 {
                    if !tris.near(Vec3::new(p.x, y, p.y), 0.2) {
                        open += 1;
                        if m > r {
                            above += 0.25 * 0.5;
                        } else {
                            below += 0.25 * 0.5;
                        }
                    }
                    y += 0.25;
                }
                if open > 0 && std::env::var_os("ND_PROBE_WHY").is_some() && open >= 8 {
                    let q = p + side * sgn * 0.1;
                    let lot = w.parcels.at(q).and_then(|i| w.parcels.parcels.get(i)).is_some_and(|x| x.lot.is_some());
                    let other = roads.segments_in_box(q - Vec2::splat(25.0), q + Vec2::splat(25.0)).filter(|&o| o != sid && roads.segment(o).alive && !roads.segment(o).tunnel).find(|&o| {
                        let os = roads.segment(o);
                        let (oa, ob) = roads.segment_points(o);
                        let reach = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.6 } + 0.5;
                        nd_sim::roads::project_on_segment(q, oa, ob).1.distance(q) < reach
                    });
                    let oh = other.map(|o| {
                        let (oa, ob) = roads.segment_points(o);
                        let (ot, oq) = nd_sim::roads::project_on_segment(q, oa, ob);
                        format!("{:.2} (off its line {:.1} m, hold {:?})", w.road_height(o, ot), oq.distance(q), nd_sim::landscape::earthwork_hold(&w.landscape, roads, &w.road_z, &w.road_inner, o))
                    });
                    println!("  open {:.2} m at ({:.1},{:.1}) seg {:?} t {:.2} verge {:.2} ground {:.2}: beyond on a lot {lot}, on way {:?} at {:?}", open as f32 * 0.25, p.x, p.y, sid, t, r, m, other, oh);
                }
                if open > 0 {
                    let q = p + side * sgn * 0.1;
                    let on_way = roads.segments_in_box(q - Vec2::splat(25.0), q + Vec2::splat(25.0)).filter(|&o| o != sid && roads.segment(o).alive && !roads.segment(o).tunnel).find(|&o| {
                        let os = roads.segment(o);
                        let (oa, ob) = roads.segment_points(o);
                        let reach = os.half_width() + if os.is_street() && !os.fronts_nothing() { nd_sim::zoning::SIDEWALK } else { 0.6 } + 0.5;
                        nd_sim::roads::project_on_segment(q, oa, ob).1.distance(q) < reach
                    });
                    let why = match on_way {
                        Some(o) if bench_flags[o.0 as usize] => "beyond: a bench way",
                        Some(_) => "beyond: a way not in a bench",
                        None => "beyond: ground",
                    };
                    *open_by.entry(why).or_default() += 0.5;
                    open_m += 0.5;
                    seg_open += 0.5;
                    open_area += open as f32 * 0.25 * 0.5;
                    if open > worst.2 {
                        worst = (m - r, p, open);
                    }
                }
            }
        }
        if area.is_some() && (seg_gap > 0.0) {
            println!("bench seg {:?} kind {:?} len {:.1} face {:.1}: edge with a gap {:.1} m, open {:.1} m", sid, seg.kind, len, face, seg_gap, seg_open);
        }
    }
    println!("bench edges {edge_m:.0} m, with a verge-ground gap {gap_m:.0} m, open (see-through) {open_m:.0} m, open face {open_area:.1} m2 (ground above the verge {above:.1}, below {below:.1})");
    let mut by: Vec<_> = open_by.into_iter().collect();
    by.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in by {
        println!("  open {k}: {v:.0} m");
    }
    println!("beside cut-out lots: edge {lot_edge:.0} m, with a verge-floor gap {lot_gap:.0} m, open {lot_open:.1} m, open face {lot_area:.1} m2 (works + lot floors/sides)");
    println!("worst open column: gap {:.1} m at ({:.1},{:.1}), {:.2} m open", worst.0, worst.1.x, worst.1.y, worst.2 as f32 * 0.25);
    // Undercroft bays: the floor is flat at the drawn ground under its middle.
    if let Some((c, r)) = area {
        for bay in &w.undercroft.bays {
            if bay.pos.distance(c) > r + bay.len {
                continue;
            }
            let g0 = nd_procgen::drawn_ground::height(&w, bay.pos);
            let along = bay.dir.normalize_or_zero();
            let across = along.perp();
            let (hl, hw) = (bay.len * 0.5, bay.width * 0.5);
            let devs: Vec<String> = [(-hl, -hw), (hl, -hw), (hl, hw), (-hl, hw)]
                .iter()
                .map(|&(u, v)| format!("{:+.1}", nd_procgen::drawn_ground::height(&w, bay.pos + along * u + across * v) - g0))
                .collect();
            println!(
                "bay {} at ({:.1},{:.1}) len {:.1} width {:.1} use {:?} walkway {} park {} clearance {:.1} level {:.1} under {:?} ground {:.2} corners-centre {}",
                bay.id, bay.pos.x, bay.pos.y, bay.len, bay.width, bay.use_, bay.walkway, bay.park, bay.clearance, bay.level, bay.under, g0, devs.join(" ")
            );
        }
    }
}
