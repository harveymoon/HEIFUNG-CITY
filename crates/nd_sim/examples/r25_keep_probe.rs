//! [r25-keep] (PT30-13) Probe: what road works and a rezoning pull down on
//! a saved city. Not part of the game.
//! `r25_keep_probe <save> noop`
//! `r25_keep_probe <save> near <x> <y> <r>`: streets and buildings there
//! `r25_keep_probe <save> tee <x> <y> [len]`: a side street off the street nearest (x,y), each side
//! `r25_keep_probe <save> tees <n>`: n side streets off built streets over the city
//! `r25_keep_probe <save> widen <x> <y>`: the road gesture nearest (x,y) gets a lane more each way
//! `r25_keep_probe <save> ring <x> <y> [r]`: a roundabout at the junction nearest (x,y)
//! `r25_keep_probe <save> rezone <x> <y> <r> [res|com|ind]`: repaint the built parcels within r
use nd_sim::roads::RoadKind;
use nd_sim::zoning::LandUse;
use nd_sim::{BuildingId, Gesture, Vec2, World};
use std::collections::BTreeSet;

fn standing(w: &World) -> BTreeSet<BuildingId> {
    w.buildings.iter().filter(|(_, b)| b.demolition.is_none()).map(|(id, _)| id).collect()
}

fn at(w: &World, b: BuildingId) -> Vec2 {
    w.buildings.get(b).and_then(|x| w.lots.get(x.lot)).map_or(Vec2::ZERO, |l| l.center)
}

/// Implement the active project and report what went, against the preview.
fn run(base: &World, w: &mut World, label: &str, line: &[Vec2]) -> (usize, usize) {
    let before = standing(w);
    let places: Vec<(BuildingId, Vec2, String, Vec<Vec2>)> = before.iter().map(|b| (*b, at(w, *b), w.buildings[*b].name.clone(), w.lots.get(w.buildings[*b].lot).map(|l| l.polygon.clone()).unwrap_or_default())).collect();
    let check = w.active_project_check();
    if let Some(why) = &check.refusal {
        println!("{label}: refused: {why}");
        return (0, 0);
    }
    let shown: BTreeSet<BuildingId> = check.lost.iter().copied().collect();
    let t = std::time::Instant::now();
    if let Err(e) = w.try_implement() {
        println!("{label}: refused: {e}");
        return (0, 0);
    }
    let dt = t.elapsed();
    let after = standing(w);
    let lost: Vec<BuildingId> = before.difference(&after).copied().collect();
    let unshown = lost.iter().filter(|b| !shown.contains(b)).count();
    let kept_shown = shown.iter().filter(|b| !lost.contains(b)).count();
    let reshaped = places.iter().filter(|(b, _, _, poly)| after.contains(b) && w.lots.get(w.buildings[*b].lot).is_some_and(|l| l.polygon != *poly)).count();
    println!("{label}: lost {} (preview listed {}, lost unlisted {unshown}, listed kept {kept_shown}); standing lots reshaped {reshaped}; implement {dt:?}", lost.len(), shown.len());
    let mut far = 0;
    for b in &lost {
        let (_, p, name, poly) = places.iter().find(|(x, ..)| x == b).unwrap();
        let d = if line.len() >= 2 { nd_sim::geom::distance_to_polyline(*p, line) } else { 0.0 };
        let edge = if line.len() >= 2 { poly.iter().map(|c| nd_sim::geom::distance_to_polyline(*c, line)).fold(f32::MAX, f32::min) } else { 0.0 };
        let reason = w.buildings.get(*b).and_then(|x| x.demolition.as_ref()).map(|d| format!("{:?}", d.reason)).unwrap_or_else(|| "removed".into());
        let city = base.is_city_building(*b);
        if std::env::var_os("ND_KEEP_DEBUG").is_some() {
            let x = &base.buildings[*b];
            let l = base.lots.get(x.lot);
            let members: Vec<_> = base.parcels.parcels.iter().filter(|q| q.lot == Some(x.lot)).map(|q| q.land_use).collect();
            println!("      debug: use {:?} lot use {:?} landlocked {:?} construction {} parking {} extra lots {} member parcels {:?}", x.land_use, l.map(|l| l.land_use), l.map(|l| l.landlocked), x.construction.is_some(), x.is_parking(), x.plot.extra_lots.len(), members);
        }
        if edge > 12.0 {
            far += 1;
        }
        println!("   lost {name} at ({:.0},{:.0}): centre {d:.0} m, nearest corner {edge:.0} m from the works; {reason}{}", p.x, p.y, if city { " CITY" } else { "" });
    }
    (lost.len(), far)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = World::from_save_bytes(&std::fs::read(&a[1]).unwrap()).expect("load");
    let f = |i: usize| a.get(i).and_then(|s| s.parse::<f32>().ok());
    println!("loaded: {} buildings standing, {} lots, day {}", standing(&base).len(), base.lots.len(), base.clock.day());
    match a.get(2).map(String::as_str) {
        Some("noop") => {
            let mut w = base.clone();
            let before = standing(&w);
            w.rebuild_from_plan();
            let after = standing(&w);
            println!("no-change rebuild: lost {}", before.difference(&after).count());
            for b in before.difference(&after).take(20) {
                println!("   lost {} at {:?}", base.buildings[*b].name, at(&base, *b));
            }
        }
        Some("near") => {
            let (p, r) = (Vec2::new(f(3).unwrap(), f(4).unwrap()), f(5).unwrap_or(80.0));
            for (sid, s) in base.roads.alive_segments() {
                let (x, y) = base.roads.segment_points(sid);
                if nd_sim::geom::distance_to_polyline(p, &[x, y]) < r {
                    println!("seg {sid:?} ({:.0},{:.0})-({:.0},{:.0}) {:?} {}+{} {}", x.x, x.y, y.x, y.y, s.kind, s.lanes_fwd, s.lanes_bwd, base.streets.of(sid).map(|s| s.name.clone()).unwrap_or_default());
                }
            }
            for (id, b) in base.buildings.iter() {
                let c = at(&base, id);
                if c.distance(p) < r {
                    println!("bld {} ({:.0},{:.0}) {:?} floors {} demolition {:?}", b.name, c.x, c.y, b.land_use, b.floors, b.demolition.as_ref().map(|d| (d.reason, d.progress)));
                }
            }
        }
        Some("tee") => {
            let p = Vec2::new(f(3).unwrap(), f(4).unwrap());
            let len = f(5).unwrap_or(70.0);
            tee(&base, p, len);
        }
        Some("tees") => {
            let n = f(3).unwrap_or(10.0) as usize;
            let segs: Vec<Vec2> = base.roads.alive_segments().filter(|(_, s)| s.is_street() && !s.fronts_nothing()).map(|(sid, _)| base.roads.segment_points(sid)).filter(|(x, y)| x.distance(*y) > 50.0).map(|(x, y)| (x + y) * 0.5).collect();
            let (mut total, mut far, mut done) = (0, 0, 0);
            let mut k = 0usize;
            while done < n && k < segs.len() {
                let p = segs[(k * 7919) % segs.len()];
                k += 1;
                if base.buildings.iter().filter(|(_, b)| b.demolition.is_none()).filter(|(id, _)| at(&base, *id).distance(p) < 45.0).count() < 4 {
                    continue;
                }
                let (l, fr) = tee(&base, p, 70.0);
                total += l;
                far += fr;
                done += 1;
            }
            println!("TOTAL over {done} places (two side streets each): lost {total}, of them more than 12 m from the works {far}");
        }
        Some("widen") => {
            let p = Vec2::new(f(3).unwrap(), f(4).unwrap());
            let best = base
                .master
                .gestures
                .iter()
                .filter_map(|(id, g)| match g {
                    Gesture::Road { points, kind: RoadKind::Street, .. } if points.len() >= 2 => Some((*id, g.clone(), nd_sim::geom::distance_to_polyline(p, points))),
                    _ => None,
                })
                .min_by(|x, y| x.2.total_cmp(&y.2));
            let Some((id, g, d)) = best else { return println!("no road gesture") };
            let Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only } = g else { unreachable!() };
            println!("widening gesture {id:?} ({d:.0} m off), {lanes_fwd}+{lanes_bwd} -> {}+{}, {} points", lanes_fwd + 1, lanes_bwd + 1, points.len());
            let mut w = base.clone();
            w.project = None;
            w.set_gesture(id, Gesture::Road { points: points.clone(), lanes_fwd: lanes_fwd + 1, lanes_bwd: lanes_bwd + 1, curved, kind, elevation, car_only }, true);
            run(&base, &mut w, "widen", &points);
        }
        Some("ring") => {
            let p = Vec2::new(f(3).unwrap(), f(4).unwrap());
            let r = f(5).unwrap_or(14.0);
            let Some(n) = base.roads.node_near(p, 60.0) else { return println!("no junction") };
            let c = base.roads.node(n).pos;
            let mut w = base.clone();
            w.project = None;
            w.add_gesture(Gesture::Roundabout { center: c, radius: r, lanes: 1, level: 0.0 });
            run(&base, &mut w, &format!("roundabout r {r} at ({:.0},{:.0})", c.x, c.y), &[c, c + Vec2::new(0.1, 0.0)]);
        }
        Some("rezone") => {
            let (p, r) = (Vec2::new(f(3).unwrap(), f(4).unwrap()), f(5).unwrap_or(80.0));
            let lu = match a.get(6).map(String::as_str) {
                Some("res") => LandUse::Residential,
                Some("ind") => LandUse::Industrial,
                _ => LandUse::Commercial,
            };
            let ids: Vec<usize> = base.parcels.parcels.iter().enumerate().filter(|(_, q)| q.center.distance(p) < r && q.land_use.is_some_and(|l| l != lu)).map(|(i, _)| i).collect();
            let built = ids.iter().filter(|i| base.parcels.parcels[**i].lot.and_then(|l| base.lots.get(l)).is_some_and(|l| l.building.is_some())).count();
            let mut w = base.clone();
            w.project = None;
            let (_, n) = w.paint_parcels(&ids, Some(lu), None);
            println!("repaint to {lu:?}: {} parcels in reach ({built} built), {n} painted", ids.len());
            let before: Vec<(BuildingId, LandUse)> = standing(&w).into_iter().filter(|b| at(&w, *b).distance(p) < r).map(|b| (b, w.buildings[b].land_use)).collect();
            run(&base, &mut w, "rezone", &[]);
            let mut odd = 0;
            for (b, was) in &before {
                if let Some(x) = w.buildings.get(*b).filter(|x| x.demolition.is_none()) {
                    let lot_lu = w.lots.get(x.lot).map(|l| l.land_use);
                    if lot_lu != Some(*was) {
                        odd += 1;
                    }
                }
            }
            println!("   standing buildings in reach {}; of them on a lot now of another use than the building's: {odd}", before.len());
        }
        _ => println!("see the file's head for the modes"),
    }
}

/// A side street off the street nearest `p`, once to each side. Returns
/// (lost, lost more than 12 m from the works).
fn tee(base: &World, p: Vec2, len: f32) -> (usize, usize) {
    let Some((sid, _, q)) = base.roads.nearest_where(p, |s| s.is_street()) else {
        println!("no street");
        return (0, 0);
    };
    let (x, y) = base.roads.segment_points(sid);
    let dir = (y - x).normalize_or_zero();
    let n = Vec2::new(-dir.y, dir.x);
    let name = base.streets.of(sid).map(|s| s.name.clone()).unwrap_or_default();
    let (mut total, mut far) = (0, 0);
    for side in [1.0f32, -1.0] {
        let pts = vec![q, q + n * side * len];
        let mut w = base.clone();
        w.project = None;
        w.add_gesture(Gesture::Road { points: pts.clone(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        let (l, fr) = run(base, &mut w, &format!("side street off {name} at ({:.0},{:.0}) to ({:.0},{:.0})", q.x, q.y, pts[1].x, pts[1].y), &pts);
        total += l;
        far += fr;
    }
    (total, far)
}
