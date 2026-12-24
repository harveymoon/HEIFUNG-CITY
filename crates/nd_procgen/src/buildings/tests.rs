use super::*;
use nd_sim::roads::RoadNetwork;
use nd_sim::zoning::{generate_lots, Zone, ZoneId};
use slotmap::SlotMap;

fn lots(poly: Vec<Vec2>, lu: LandUse) -> Vec<Lot> {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-120.0, -300.0), Vec2::new(60.0, 300.0)], 1, 1);
    let zone = Zone { polygon: poly, land_use: lu };
    let mut lots = SlotMap::with_key();
    generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
    lots.values().cloned().collect()
}

fn check_mesh(g: &Geometry, what: &str) {
    for (s, m) in g.iter() {
        assert_eq!(m.positions.len(), m.uvs.len(), "{what} {s:?} uv count");
        assert_eq!(m.positions.len(), m.tangents.len(), "{what} {s:?} tangent count");
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())), "{what} {s:?} has NaN");
        assert!(m.normals.iter().all(|p| p.iter().all(|v| v.is_finite())), "{what} {s:?} has NaN normals");
        assert!(m.uvs.iter().all(|p| p.iter().all(|v| v.is_finite())), "{what} {s:?} has NaN uvs");
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()), "{what} {s:?} bad index");
    }
}

#[test]
fn every_style_builds_on_odd_parcels_without_nans() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    for lu in LandUse::ALL {
        let lots = lots(zone.clone(), lu);
        assert!(!lots.is_empty());
        let odd = lots.iter().find(|l| l.polygon.len() != 4).unwrap_or(&lots[0]);
        for style in Style::ALL {
            for (lot, floors) in [(&lots[0], 6u8), (odd, 2u8)] {
                for tier in [Tier::Low, Tier::Mid, Tier::High] {
                    let g = generate_styled(lot, lu, floors, tier, 0.7, 42, style, &rules, &pal);
                    assert!(g.triangle_count() > 0, "{style:?} produced nothing");
                    check_mesh(&g, &format!("{style:?}"));
                    flat_paint_only(&g, &format!("{style:?}"));
                }
            }
        }
    }
}

/// [r39-roads] (PT31-13) `Surface::Paint` is marking paint: unlit, brighter
/// by day, no shadow. A lifeguard's cabin, hulls, crates and buoys were made
/// of it; painted solid things are `Matte`.
fn flat_paint_only(g: &Geometry, what: &str) {
    for n in &g.get(Surface::Paint).normals {
        assert!(n[1] > 0.9, "{what}: marking paint on a face that is not the ground ({n:?})");
    }
}

/// Two touching solar parcels drawn as one field: the tracker grid runs
/// across the seam, no tracker is placed twice or too close, and the
/// pair holds at least as many as the two lone plants did; the
/// generator draws a pedestal under every tracker the renderer turns.
/// Two touching wind farms share one turbine grid that keeps its
/// spacing across the seam.
#[test]
fn touching_plants_are_drawn_as_one_field() {
    use nd_sim::geom::shared_boundary;
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let all = lots(zone, LandUse::Industrial);
    let (a, b) = all
        .iter()
        .enumerate()
        .find_map(|(i, a)| all.iter().skip(i + 1).find(|b| shared_boundary(&a.polygon, &b.polygon) >= 10.0 && a.area() > 600.0 && b.area() > 600.0).map(|b| (a, b)))
        .expect("two touching parcels");
    let pair = [a, b];
    let fields: Vec<PlantField> = (0..2).map(|i| PlantField::new(&pair, i, 7).unwrap()).collect();
    assert!(PlantField::new(&pair[..1], 0, 7).is_none(), "a field of one is a lone plant");
    let draw = |lot: &Lot, kind: PowerPlantKind, field: Option<&PlantField>| {
        let extras = Extras { plant: Some(kind), animated_rotors: true, field, ..Extras::default() };
        generate_building(lot, LandUse::Industrial, 1, Tier::Mid, 1.0, 11, &rules, &pal, &extras)
    };
    let lone: usize = pair.iter().map(|l| solar_trackers(l, None).len()).sum();
    let merged: Vec<Vec3> = (0..2).flat_map(|i| {
        let g = draw(pair[i], PowerPlantKind::Solar, Some(&fields[i]));
        check_mesh(&g, "solar field");
        // Pedestals only: the panels are the renderer's.
        assert!(g.get(Surface::Glow).positions.len() < 400, "animated panels and their rim lights are left out");
        solar_trackers(pair[i], Some(&fields[i])).into_iter().map(|t| Vec3::new(t.pos.x, 0.0, t.pos.y)).collect::<Vec<_>>()
    }).collect();
    assert!(merged.len() >= lone, "a field holds {} trackers, the two plants alone {lone}", merged.len());
    for (i, p) in merged.iter().enumerate() {
        assert!(merged[i + 1..].iter().all(|q| q.distance(*p) > power::SOLAR_PITCH * 0.95), "trackers at {p} too close or placed twice");
    }
    // Every tracker stands on one of the pair and its panel stays on it.
    for p in &merged {
        let q = Vec2::new(p.x, p.z);
        assert!(pair.iter().any(|l| nd_sim::zoning::point_in_polygon(q, &l.polygon)));
    }
    // Some panel row crosses the seam: panels on both sides within a
    // pitch of it, on the same row line.
    let seam_mid = {
        let n = a.polygon.len();
        (0..n).map(|k| (a.polygon[k], a.polygon[(k + 1) % n])).find(|(p, q)| fields[0].is_seam(*p, *q)).map(|(p, q)| (p + q) * 0.5).expect("a seam")
    };
    assert!(merged.iter().filter(|p| Vec2::new(p.x, p.z).distance(seam_mid) < 40.0).count() >= 4, "trackers run up to the seam");

    let sites: Vec<Turbine> = (0..2).flat_map(|i| wind_turbines(pair[i], 5, Some(&fields[i]))).collect();
    let lone_sites: usize = pair.iter().map(|l| wind_turbines(l, 5, None).len()).sum();
    assert!(sites.len() >= lone_sites, "field {} turbines, alone {lone_sites}", sites.len());
    for (i, t) in sites.iter().enumerate() {
        assert!(pair.iter().any(|l| nd_sim::zoning::point_in_polygon(t.pos, &l.polygon)));
        for u in &sites[i + 1..] {
            assert!(t.pos.distance(u.pos) >= power::TURBINE_SPACING * 0.95, "turbines {} apart", t.pos.distance(u.pos));
        }
    }
    // The generator draws a mast for every turbine the renderer spins.
    for i in 0..2 {
        let g = draw(pair[i], PowerPlantKind::Wind, Some(&fields[i]));
        check_mesh(&g, "wind field");
    }
}

/// [r25-quickfix] PT31-19: a tower crane is one of the standard models,
/// whole (a 30, 40 or 50 m jib), on every lot however tight: no toy crane
/// with its jib cut at the fence. Its counter-jib is in proportion.
#[test]
fn tower_cranes_come_in_standard_jibs() {
    assert_eq!(crane_jib(12.0, 45.0), 30.0);
    assert_eq!(crane_jib(33.0, 45.0), 40.0);
    assert_eq!(crane_jib(12.0, 70.0), 40.0);
    assert_eq!(crane_jib(12.0, 120.0), 50.0);
    assert_eq!(crane_jib(80.0, 45.0), 50.0, "never past the longest model");
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let all = lots(zone, LandUse::Commercial);
    let mut seen = 0;
    for (i, lot) in all.iter().enumerate() {
        let g = generate_building(lot, LandUse::Commercial, 15, Tier::High, 1.0, 7 + i as u64, &rules, &pal, &Extras { construction: Some(0.5), animated_cranes: true, ..Extras::default() });
        for rig in &g.cranes {
            seen += 1;
            // The head about the mast: the jib along +x, the counter-jib along -x.
            let xs = rig.head.iter().flat_map(|(_, m)| m.positions.iter()).map(|p| p[0]);
            let (lo, hi) = xs.fold((0.0f32, 0.0f32), |(lo, hi), x| (lo.min(x), hi.max(x)));
            assert!(CRANE_JIBS.iter().any(|j| (hi - j).abs() < 2.5), "lot {i} ({:.0} m2): a jib of {hi:.1} m is no standard model", lot.area());
            assert!(-lo >= hi * 0.25 && -lo <= hi * 0.4, "lot {i}: counter-jib {:.1} m for a {hi:.1} m jib", -lo);
        }
    }
    assert!(seen >= all.len() / 2, "tower cranes on {seen} of {} fifteen-storey sites", all.len());
}

/// A tall job's tower crane: its head goes to the renderer when asked
/// (and is missing from the site's mesh), paints vary from site to
/// site, some carry a lit billboard, and the slew is a pure function of
/// working time.
#[test]
fn tower_cranes_hand_their_heads_over_and_vary_by_site() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let all = lots(zone, LandUse::Commercial);
    let lot = all.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let mut paints = Vec::new();
    let (mut with_ad, mut without_ad) = (0, 0);
    for seed in 0..40u64 {
        let site = |animated_cranes| generate_building(lot, LandUse::Commercial, 12, Tier::High, 1.0, seed, &rules, &pal, &Extras { construction: Some(0.5), animated_cranes, ..Extras::default() });
        let whole = site(false);
        let mast_only = site(true);
        assert!(whole.cranes.is_empty());
        let rigs = &mast_only.cranes;
        assert_eq!(rigs.len(), 1, "one crane on a twelve-storey job");
        let rig = &rigs[0];
        check_mesh(&rig.head, "crane head");
        // A slewing crane carries a full counter-jib (a still one keeps
        // it inside the fence), so the head is at least what was there.
        assert!(mast_only.triangle_count() + rig.head.triangle_count() >= whole.triangle_count(), "the head is moved out, nothing lost");
        assert!(rig.head.iter().flat_map(|(_, m)| m.positions.iter()).all(|p| Vec2::new(p[0], p[2]).length() < 60.0), "head drawn about the mast: {:?}", rig.head.iter().flat_map(|(_, m)| m.positions.iter()).map(|p| Vec2::new(p[0], p[2]).length()).fold(0.0f32, f32::max));
        assert!(nd_sim::zoning::point_in_polygon(rig.pos, &lot.polygon), "the mast stands on the site");
        let p = crane_paint(seed);
        if !paints.contains(&p) {
            paints.push(p);
        }
        // The billboard is the only glow besides the three aviation
        // lights ([r25-art] apex, nose and tail; there were two).
        if rig.head.get(Surface::Glow).positions.len() > 3 * 24 {
            with_ad += 1;
        } else {
            without_ad += 1;
        }
    }
    assert!(paints.len() >= 3, "crane paints {paints:?}");
    assert!(with_ad > 0 && without_ad > 0, "{with_ad} cranes with a billboard, {without_ad} without");
    // The slew: deterministic, bounded, one heading per lift.
    for seed in [1u64, 2, 99] {
        let mut headings = Vec::new();
        for m in 0..400u64 {
            let a = crane_slew(seed, m);
            assert_eq!(a, crane_slew(seed, m));
            assert!(a.abs() <= CRANE_SLEW_RANGE);
            assert_eq!(a, crane_slew(seed, m - m % CRANE_LIFT_MINUTES), "steady through a lift");
            if !headings.contains(&a) {
                headings.push(a);
            }
        }
        assert!(headings.len() > 20, "a new heading for most lifts");
    }
}

/// Lots from a zone cut by straight, diagonal and curved roads.
pub(super) fn many_lots(lu: LandUse) -> Vec<Lot> {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-400.0, -40.0), Vec2::new(400.0, -40.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-120.0, -300.0), Vec2::new(60.0, 300.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-400.0, 200.0), Vec2::new(400.0, 200.0)], 1, 1);
    let curve: Vec<Vec2> = (0..=20).map(|i| {
        let t = i as f32 / 20.0;
        Vec2::new(-300.0 + 600.0 * t, 80.0 + 60.0 * (t * std::f32::consts::TAU).sin())
    }).collect();
    roads.add_polyline(&curve, 1, 1);
    let zone = Zone { polygon: vec![Vec2::new(-300.0, -20.0), Vec2::new(300.0, -20.0), Vec2::new(300.0, 180.0), Vec2::new(-300.0, 180.0)], land_use: lu };
    let mut lots = SlotMap::with_key();
    generate_lots(ZoneId::default(), &zone, &roads, &mut lots, &[]);
    lots.values().filter(|l| l.usable()).cloned().collect()
}

fn frame_poly(f: &Frame, lot: &Lot) -> Vec<Vec2> {
    lot.polygon.iter().map(|p| f.to_local(*p)).collect()
}

/// How far a world point lies outside the lot's outline (zero inside).
/// The outline, not its bounding box: a triangular corner lot has a lot
/// of box that is somebody else's land.
fn outside_by(q: Vec2, lot: &Lot) -> f32 {
    if point_in_polygon(q, &lot.polygon) { 0.0 } else { parts::distance_to_boundary(q, &lot.polygon) }
}

/// Distance from a point to the track corridor a station or yard was
/// given: the platform segment widened by `half`.
fn outside_corridor(q: Vec2, link: &RailLink, half: f32) -> f32 {
    let (_, p) = nd_sim::roads::project_on_segment(q, link.platform[0], link.platform[1]);
    (q.distance(p) - half).max(0.0)
}

/// Worst overshoot, lowest and highest vertex of a building, with a
/// description of the worst offender.
fn extent(g: &Geometry, lot: &Lot, link: Option<&RailLink>) -> (f32, f32, f32, String) {
    let frame = Frame::from_lot(lot);
    let (mut over, mut top, mut low) = (0.0f32, 0.0f32, 0.0f32);
    let mut culprit = String::new();
    // [r4-style] The detail layers stand by the lot as the base does.
    for (surface, m) in g.iter().chain(crate::surface::Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l))) {
        for p in &m.positions {
            let q = Vec2::new(p[0], p[2]);
            let mut d = outside_by(q, lot);
            // [r36-trees] A crown's leaf cards are ragged past its lobes:
            // they may overhang the lot line 0.6 m more, as real crowns
            // overhang a fence.
            if surface == crate::surface::Surface::Leaves {
                d -= 0.6;
            }
            if let Some(l) = link {
                // Platforms, sidings, apron and the gantry reach out to
                // the track by design; they must stay in its corridor.
                let half = if l.kind == RailFacility::FreightYard { 19.0 } else { 10.0 };
                d = d.min(outside_corridor(q, l, half));
            }
            if d > over {
                over = d;
                let l = frame.to_local(q);
                culprit = format!("{surface:?} at local ({:.1}, {:.1}) y {:.1}", l.x, l.y, p[1]);
            }
            if p[1] < low {
                low = p[1];
                if over <= 0.0 {
                    let l = frame.to_local(q);
                    culprit = format!("{surface:?} at local ({:.1}, {:.1}) y {:.1}", l.x, l.y, p[1]);
                }
            }
            top = top.max(p[1]);
        }
    }
    (over, top, low, culprit)
}

/// Triangles a style may spend on a lot: a base, a share per floor for
/// facades, and a share per square metre for yards and parks.
/// [r17-logos] Signs spell real letters now (stroke font, about 12
/// triangles a letter where a lit block was 2): 600 more for them.
/// [r36-trees] (fix 4) The base mesh's far-crown triangles (leaves whose
/// three UVs are a far shell's, `trees::LeafCell::in_shell`).
fn far_crown_triangles(g: &Geometry) -> usize {
    let m = &g.parts[crate::surface::Surface::Leaves.index()];
    m.indices.chunks_exact(3).filter(|t| t.iter().all(|&i| crate::trees::LeafCell::in_shell(m.uvs[i as usize]))).count()
}

/// [r36-trees] (fix 5) The far-crown triangles a lot may have: a dense
/// wood's worth (a grown crown is three to five 30-triangle lobes, crowns
/// about 6 m apart) over its area, and a few crowns on any lot.
fn far_crown_budget(lot: &Lot) -> usize {
    600 + (polygon_area(&lot.polygon).abs() * 3.0) as usize
}

/// ([r45-homes] 4,600 and up, before the lots' outlines lost their hairlines:
/// cut a little otherwise, three of the parks below came out 3% over.)
fn budget(floors: u8, lot: &Lot) -> usize {
    4900 + 300 * floors as usize + 2 * polygon_area(&lot.polygon).abs() as usize
}

/// Building sites at every stage stay on their lot and are well formed.
#[test]
fn construction_sites_stay_on_their_lot() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut stood = (0, 0);
    let mut worst: Vec<String> = Vec::new();
    for lu in LandUse::ALL {
        let lots = many_lots(lu);
        for (li, lot) in lots.iter().enumerate() {
            for (seed, floors, tier) in [(1u64, 2u8, Tier::Low), (7, 9, Tier::Mid), (13, 30, Tier::High)] {
                for progress in [0.0f32, 0.05, 0.3, 0.55, 0.8, 0.96, 1.0] {
                    let extras = Extras { construction: Some(progress), ..Extras::default() };
                    let g = generate_building(lot, lu, floors, tier, 1.0, seed + li as u64, &rules, &pal, &extras);
                    assert!(g.triangle_count() > 0, "site at {progress} on {lu:?} lot {li} drew nothing");
                    check_mesh(&g, &format!("site at {progress} on {lu:?} lot {li}"));
                    let (over, top, low, culprit) = extent(&g, lot, None);
                    // [r45-people] Wherever the crew may stand is a floor on the
                    // lot, with room for each and nothing drawn through them.
                    for (i, p) in g.footholds.iter().enumerate() {
                        let inside = nd_sim::geom::point_in_polygon(glam::Vec2::new(p.x, p.z), &lot.polygon);
                        let apart = g.footholds[..i].iter().all(|q| q.distance(*p) > 0.9);
                        let through = g.parts.iter().flat_map(|m| &m.positions).any(|v| {
                            let d = glam::Vec3::from(*v) - *p;
                            d.y > 0.3 && d.y < 1.9 && d.x.hypot(d.z) < 0.35
                        });
                        assert!(inside && p.y > 0.0 && p.y < top && apart && !through, "site at {progress} on {lu:?} lot {li}: nobody can stand at {p}");
                    }
                    if (0.05..0.97).contains(&progress) {
                        stood.0 += usize::from(g.footholds.len() >= 3);
                        stood.1 += 1;
                    }
                    // Scaffolding and hoarding are dense, and a site is temporary: it
                    // gets twice the finished building's budget.
                    let site_budget = budget(floors, lot) * 2;
                    if over > 1.0 || top > (60.0 + floors as f32 * 5.0).max(90.0) || low < -0.3 || g.triangle_count() > site_budget {
                        let frame = Frame::from_lot(lot);
                        let (plo, phi) = parts::bounds(&frame_poly(&frame, lot));
                        worst.push(format!("{lu:?} lot {li} floors {floors} at {progress}: overshoots {over:.1} m, top {top:.0} m, low {low:.1}, {} tris ({} verts, local {:.0}..{:.0} x {:.0}..{:.0}): {culprit}", g.triangle_count(), lot.polygon.len(), plo.x, phi.x, plo.y, phi.y));
                    }
                }
            }
        }
    }
    assert!(worst.is_empty(), "{} sites leave their lot or budget:\n{}", worst.len(), worst.join("\n"));
    assert!(stood.0 * 10 > stood.1 * 8, "a crew finds room on only {} of {} sites", stood.0, stood.1);
}

/// The site's small ground-level triangles (wholly under `y_max`, no
/// edge over 7 m: the yard's clutter, not the hoarding runs or the
/// sheeting down the scaffold) as millimetre-rounded vertices, sorted.
fn low_tris(g: &Geometry, y_max: f32) -> Vec<(String, [[i64; 3]; 3])> {
    let mut out = Vec::new();
    for (s, m) in g.iter() {
        for t in m.indices.chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            let small = (0..3).all(|k| Vec3::from(v[k]).distance(Vec3::from(v[(k + 1) % 3])) < 7.0);
            if small && v.iter().all(|p| p[1] < y_max) {
                out.push((format!("{s:?}"), v.map(|p| p.map(|x| (x * 1000.0).round() as i64))));
            }
        }
    }
    out.sort();
    out
}

/// `small` is contained in `big`, counting repeats.
fn is_sub_multiset<T: Ord>(small: &[T], big: &[T]) -> bool {
    let mut j = 0;
    for x in small {
        while j < big.len() && big[j] < *x {
            j += 1;
        }
        if j == big.len() || big[j] != *x {
            return false;
        }
        j += 1;
    }
    true
}

/// A progress step keeps the yard where it was: the cabin, the truck,
/// the heaps, the stacks still there and the crew on the ground do not
/// jump when the structure gains a floor (the stacks only thin out).
#[test]
fn construction_clutter_is_stable_across_progress() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut checked = 0;
    for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Industrial] {
        for (li, lot) in many_lots(lu).iter().enumerate().take(12) {
            for (floors, a, b) in [(9u8, 0.30f32, 0.36f32), (20, 0.2, 0.45), (3, 0.45, 0.6)] {
                let site = |p: f32| generate_building(lot, lu, floors, Tier::Mid, 1.0, 5 + li as u64, &rules, &pal, &Extras { construction: Some(p), ..Extras::default() });
                let (early, late) = (low_tris(&site(a), 1.6), low_tris(&site(b), 1.6));
                if !is_sub_multiset(&late, &early) {
                    let extra: Vec<_> = late.iter().filter(|t| !early.contains(t)).take(6).collect();
                    panic!("{lu:?} lot {li} floors {floors}: the yard at {b} is not the yard at {a} thinned out ({} vs {} ground triangles); new: {extra:?}", late.len(), early.len());
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 20);
}

/// Demolition sites at every stage stay on their lot, are well formed,
/// and come down: by the end nothing taller than the rubble is left.
#[test]
fn demolition_sites_stay_on_their_lot() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut worst: Vec<String> = Vec::new();
    for lu in LandUse::ALL {
        let lots = many_lots(lu);
        for (li, lot) in lots.iter().enumerate() {
            for (seed, floors, tier) in [(1u64, 2u8, Tier::Low), (7, 9, Tier::Mid), (13, 30, Tier::High)] {
                for progress in [0.0f32, 0.05, 0.2, 0.45, 0.7, 0.85, 0.99, 1.0] {
                    let extras = Extras { demolition: Some(progress), ..Extras::default() };
                    let g = generate_building(lot, lu, floors, tier, 1.0, seed + li as u64, &rules, &pal, &extras);
                    let what = format!("demolition at {progress} on {lu:?} lot {li} floors {floors}");
                    assert!(g.triangle_count() > 0, "{what} drew nothing");
                    check_mesh(&g, &what);
                    let (over, top, low, culprit) = extent(&g, lot, None);
                    // [r20-photo] The site flattens the building's detail
                    // layers into its base (cut down as one), so it gets the
                    // detail's allowance (two and a half budgets, as in
                    // `geometry_stays_near_its_lot`) on top of the twice the
                    // budget it had for the building and the site's machines.
                    let (base, detail) = (g.base_triangle_count(), g.triangle_count() - g.base_triangle_count());
                    if over > 1.0 || top > (60.0 + floors as f32 * 5.0).max(90.0) || low < -0.3 || 2 * g.triangle_count() > 9 * budget(floors, lot) {
                        worst.push(format!("{what}: overshoots {over:.1} m, top {top:.0} m, low {low:.1}, {} tris ({base} base, {detail} detail, budget {}): {culprit}", g.triangle_count(), budget(floors, lot)));
                    }
                    // Machines and cranes come and go, but once the
                    // structure is down only the site is left.
                    if progress >= 0.85 && top > 8.0 {
                        worst.push(format!("{what}: still {top:.1} m tall after the structure came down"));
                    }
                }
            }
        }
    }
    assert!(worst.is_empty(), "{} demolition sites misbehave:
{}", worst.len(), worst.join("
"));
}

/// [r43-color] A scaffold's netting is see-through mesh in one quiet color,
/// the contractor's, hung where the work is and in pieces further down: never
/// a colored wall the size of the building.
#[test]
fn netting_is_a_quiet_see_through_mesh_in_pieces() {
    use crate::buildings::coat;
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let (mut netted, mut hues) = (0, std::collections::HashSet::new());
    for (li, lot) in many_lots(LandUse::Residential).iter().enumerate().take(14) {
        for lu in [LandUse::Residential, LandUse::Commercial] {
            let seed = 40 + li as u64;
            let coat = coat::pick(Style::SlabTower, None, LandUse::Commercial, Tier::Mid, seed, &[]);
            let g = generate_building(lot, lu, 24, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { construction: Some(0.8), coat, ..Extras::default() });
            let (m, tarp) = (&g.parts[Surface::Net.index()], &g.parts[Surface::Tarp.index()]);
            assert!(tarp.positions.iter().all(|p| p[1] < 12.0), "sheeting up the building");
            if m.is_empty() {
                continue;
            }
            netted += 1;
            hues.insert(coat.unwrap().paint.net);
            let mut sides: std::collections::HashMap<[i32; 2], (f32, f32)> = Default::default();
            for t in m.indices.chunks_exact(3) {
                let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                let n = m.normals[t[0] as usize];
                let e = sides.entry([(n[0] * 3.0).round() as i32, (n[2] * 3.0).round() as i32]).or_default();
                e.0 += (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
                e.1 = e.1.max(p.iter().map(|p| p.y).fold(0.0, f32::max));
            }
            let top = sides.values().map(|s| s.1).fold(0.0, f32::max);
            assert!(top > 40.0, "a tall site: {top}");
            let area: f32 = sides.values().map(|s| s.0).sum();
            // (Sides are at most the lot's outline around.)
            let around: f32 = (0..lot.polygon.len()).map(|i| lot.polygon[i].distance(lot.polygon[(i + 1) % lot.polygon.len()])).sum();
            assert!(area < 0.5 * around * top, "lot {li}: {area:.0} m2 of netting around {around:.0} m, {top:.0} m high");
            for c in &m.colors {
                let [_, a, b] = coat::lab([c[0], c[1], c[2]]);
                assert!(a.hypot(b) < 20.0, "a loud net {c:?}");
                assert!(c[3] > 0.4 && c[3] < 0.95, "you see through it: {}", c[3]);
            }
        }
    }
    assert!(netted > 8, "{netted} sites netted");
    assert!(hues.len() >= 3, "towers differ: {hues:?}");
}

/// [fix/buildings-ui] A building being stripped out for demolition has
/// its power off: no lit windows, signs or neon left on it (only the site's
/// own lamps on the hoarding), a red X on its roof, and once the strip-out
/// is under way its siding (scaffold sheeted in netting) goes up round it.
#[test]
fn demolition_sites_are_dark_and_marked() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let (mut lit_before, mut crossed, mut sided, mut n) = (0, 0, 0, 0);
    for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment] {
        for (li, lot) in many_lots(lu).iter().enumerate().take(8) {
            let seed = 7 + li as u64;
            let live = generate_building(lot, lu, 9, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { dynamic_lights: true, ..Extras::default() });
            let bright_high = |g: &Geometry| g.parts[Surface::Glow.index()].positions.iter().zip(&g.parts[Surface::Glow.index()].colors).filter(|(p, c)| p[1] > 8.0 && c[0] + c[1] + c[2] > 0.6).count();
            if bright_high(&live) > 0 {
                lit_before += 1;
            }
            let g = generate_building(lot, lu, 9, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { demolition: Some(0.02), dynamic_lights: true, ..Extras::default() });
            assert_eq!(bright_high(&g), 0, "{lu:?} lot {li}: lights left on the building coming down");
            let marked = g.parts[Surface::Glow.index()].colors.iter().filter(|c| c[3] >= WINDOW_LIGHT_MARK).count();
            assert_eq!(marked, 0, "{lu:?} lot {li}: window lights left for the renderer to switch on");
            let red = |g: &Geometry| g.parts[Surface::Matte.index()].positions.iter().zip(&g.parts[Surface::Matte.index()].colors).any(|(p, c)| p[1] > 4.0 && (c[0] - 0.85).abs() < 0.01 && c[1] < 0.1);
            if red(&g) {
                crossed += 1;
            }
            let later = generate_building(lot, lu, 9, Tier::Mid, 1.0, seed, &rules, &pal, &Extras { demolition: Some(0.07), ..Extras::default() });
            if later.parts[Surface::Net.index()].positions.iter().any(|p| p[1] > 10.0) {
                sided += 1;
            }
            n += 1;
        }
    }
    assert!(lit_before * 2 > n, "the finished buildings were lit ({lit_before} of {n})");
    assert!(crossed * 4 > n * 3, "X on the roof of {crossed} of {n}");
    assert!(sided * 2 > n, "siding on {sided} of {n}");
}

/// A building cut part way down keeps no triangle above the cut, and
/// what is below is untouched.
#[test]
fn clipping_drops_everything_above_the_cut() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = &many_lots(LandUse::Commercial)[0];
    let mut g = generate_building(lot, LandUse::Commercial, 9, Tier::Mid, 1.0, 7, &rules, &pal, &Extras::default());
    let below = |g: &Geometry, y: f32| g.iter().flat_map(|(_, m)| m.indices.chunks_exact(3).filter(move |t| t.iter().all(|&i| m.positions[i as usize][1] <= y)).map(|_| ()).collect::<Vec<_>>()).count();
    let low_before = below(&g, 5.0);
    let points = construction::clip_above(&mut g, 12.0);
    assert!(!points.is_empty(), "walls were cut");
    let top = g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0f32, f32::max);
    assert!(top <= 12.0 + 1e-3, "nothing above the cut: {top}");
    assert_eq!(below(&g, 5.0), low_before, "the lower floors are untouched");
    check_mesh(&g, "clipped building");
}

/// Nothing a building generates may reach beyond its own lot outline
/// (a short way for canopies and kerbside clutter), dig into the
/// ground, or blow its triangle budget.
#[test]
fn geometry_stays_near_its_lot() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut worst: Vec<(f32, String)> = Vec::new();
    let mut shell_worst = (0.0f32, 0usize, 0usize);
    for lu in LandUse::ALL {
        let lots = many_lots(lu);
        assert!(lots.len() > 10, "{lu:?}: {} lots", lots.len());
        for (li, lot) in lots.iter().enumerate() {
            let span = { let (lo, hi) = parts::bounds(&lot.polygon); (hi - lo).max_element() };
            for style in Style::ALL {
                for (seed, floors, tier) in [(1u64, 2u8, Tier::Low), (7, 9, Tier::Mid), (13, 30, Tier::High)] {
                    let g = generate_styled(lot, lu, floors, tier, 0.6, seed + li as u64, style, &rules, &pal);
                    let link = style.rail_kind().map(|k| back_edge_link(lot, k));
                    let (over, top, low, culprit) = extent(&g, lot, link.as_ref());
                    // [r4-style] The budget is the base mesh's, what is drawn
                    // from anywhere; the detail layers, drawn only near the
                    // camera, get two and a half times it again.
                    // [r36-trees] (fix 4) A crown's far crown (`trees::far_shell`)
                    // is in the base mesh but drawn only past 300 m, where the
                    // near detail layers are gone (nearer it is collapsed in the
                    // vertex shader): it counts against the detail allowance.
                    let shell = far_crown_triangles(&g);
                    // [r36-trees] (fix 5) And they have their own cap, so an
                    // oversized park's far crowns cannot grow unseen (their
                    // vertices are transformed wherever the lot is drawn).
                    let area = polygon_area(&lot.polygon).abs();
                    let k = shell as f32 / far_crown_budget(lot) as f32;
                    if k > shell_worst.0 {
                        shell_worst = (k, shell, area as usize);
                    }
                    assert!(shell <= far_crown_budget(lot), "{style:?} {lu:?} lot {li}: {shell} far-crown triangles, over {} (area {area:.0} m2)", far_crown_budget(lot));
                    let tris = g.base_triangle_count() - shell;
                    // [r20-arch] The close layer (drawn within 140 m: the
                    // dense rows' upper reveals) gets its own allowance.
                    let close = g.detail_triangle_count(crate::surface::Lod::Close);
                    let detail = g.triangle_count() - tris - close;
                    let allow = 1.0;
                    // [r41-civic] The detail layers get three times the base
                    // budget (two and a half before): the civic family's
                    // third detail pass sets its windows in deep reveals
                    // under their heads and draws the walls' courses and
                    // panels in the mid band (the nine-floor civic tower,
                    // `Style::CivicTower`, came to 2.53 times). The
                    // allowance is the same for every family, not only
                    // the civic one.
                    // [p2-look] A strip mine's pit is dug down by design.
                    let low = if style.digs() { 0.0 } else { low };
                    // [r41-districts] The detail layers (mid and near together) get
                    // three and a half times the budget (two and a half before
                    // round 41), the close layer keeps two and a half. The styles that wear the wall finish
                    // (`Style::finished_walls`: the district styles, the Hong Kong and
                    // walled blocks among them) get seven times it for mid and near and
                    // four for close: the Hong Kong blocks' AC brackets, sill
                    // weathering, scaffolds and roof huts, the wall finish
                    // (`flank::finish`: patches, joints, stains, each material's grain)
                    // on the walled and fused blocks' many walls, the shadow each deep
                    // reveal casts on its glass (four triangles a window; the fused
                    // blocks went just past six) (docs/rendering_detail.md).
                    let (dk, ck) = if style.finished_walls() { (14, 8) } else { (7, 5) };
                    if over > allow || top > (60.0 + floors as f32 * 5.0).max(90.0) || low < -0.3 || tris > budget(floors, lot) || detail * 2 > dk * budget(floors, lot) || close * 2 > ck * budget(floors, lot) {
                        let frame = Frame::from_lot(lot);
                        let (plo, phi) = parts::bounds(&frame_poly(&frame, lot));
                        worst.push((over.max(-low).max((tris as f32 - budget(floors, lot) as f32) / 1000.0), format!("{style:?} {lu:?} lot {li} ({} verts, span {span:.0}, local {:.0}..{:.0} x {:.0}..{:.0}) overshoots {over:.1} m, top {top:.0} m, low {low:.1}, {tris} tris (+{detail} detail, +{close} close) of {}, floors {floors}: {culprit}", lot.polygon.len(), plo.x, phi.x, plo.y, phi.y, budget(floors, lot))));
                    }
                }
            }
        }
    }
    eprintln!("far crowns: worst {:.2} of the cap ({} triangles on {} m2)", shell_worst.0, shell_worst.1, shell_worst.2);
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    // One line per style: its worst case and how many lots it fails on.
    let mut seen: Vec<String> = Vec::new();
    for (_, w) in &worst {
        let style = w.split(' ').next().unwrap().to_string();
        if !seen.contains(&style) {
            let n = worst.iter().filter(|x| x.1.starts_with(&format!("{style} "))).count();
            eprintln!("{n:4} x {w}");
            seen.push(style);
        }
    }
    assert!(worst.is_empty(), "{} style/lot combinations reach beyond their lot or budget", worst.len());
}

/// A tower the sim gives a rooftop pad draws a helideck on its highest
/// roof, clear of everything on it, without leaving its lot or budget;
/// an unflagged tower draws none, and a flagged one always picks a
/// style that can carry a deck.
#[test]
fn rooftop_pads_sit_on_tower_roofs_and_stay_on_the_lot() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let (mut tried, mut drawn) = (0usize, 0usize);
    let mut misses: Vec<String> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for lu in [LandUse::Residential, LandUse::Commercial] {
        let lots = many_lots(lu);
        for (li, lot) in lots.iter().enumerate().take(36) {
            for style in Style::ALL.into_iter().filter(|s| s.pad_capable()) {
                let floors = 14u8;
                let seed = 3 + li as u64;
                let plain = generate_styled(lot, lu, floors, Tier::High, 1.0, seed, style, &rules, &pal);
                // Some towers carry a helipad of their own (corporate slabs).
                let built_in = plain.pads.len();
                let padded = generate_styled_extras(lot, lu, floors, Tier::High, 1.0, seed, style, &rules, &pal, &Extras { rooftop_pad: true, ..Extras::default() });
                check_mesh(&padded, "rooftop pad");
                tried += 1;
                let (over, top, low, culprit) = extent(&padded, lot, None);
                // [r20-photo] Base against the budget, detail against two
                // and a half times it (as `geometry_stays_near_its_lot`).
                let base = padded.base_triangle_count();
                let close = padded.detail_triangle_count(crate::surface::Lod::Close);
                let detail = padded.triangle_count() - base - close;
                if over > 1.0 || low < -0.3 || top > (60.0 + floors as f32 * 5.0).max(90.0) || base > budget(floors, lot) || detail * 2 > 5 * budget(floors, lot) || close * 2 > 5 * budget(floors, lot) {
                    bad.push(format!("{style:?} lot {li}: over {over:.1} top {top:.0} low {low:.1} tris {}: {culprit}", padded.triangle_count()));
                }
                assert!(padded.pads.len() <= built_in + 1, "{style:?}: one deck at most");
                let Some(p) = padded.pads.last().copied() else {
                    misses.push(format!("{style:?} lot {li}"));
                    continue;
                };
                drawn += 1;
                assert!(p.y > 8.0, "{style:?} lot {li}: the deck is up on a roof ({:.1} m)", p.y);
                // [r36-trees] Leaf cards of a roof garden's hedge may brush
                // the deck's edge, (fix pass, review r36-trees #9) but no
                // more than 0.5 m over it.
                let near = |q: &&[f32; 3]| Vec2::new(q[0], q[2]).distance(Vec2::new(p.x, p.z)) < 2.5;
                let through = plain.iter().filter(|(s, _)| *s != crate::surface::Surface::Leaves).flat_map(|(_, m)| m.positions.iter()).filter(|q| near(q) && q[1] > p.y + 0.3).count();
                assert_eq!(through, 0, "{style:?} lot {li}: the tower rises through its deck at {:.1} m", p.y);
                let leaves_over = plain.iter().filter(|(s, _)| *s == crate::surface::Surface::Leaves).flat_map(|(_, m)| m.positions.iter()).filter(|q| near(q) && q[1] > p.y + 0.5).count();
                assert_eq!(leaves_over, 0, "{style:?} lot {li}: leaves stand over its deck at {:.1} m", p.y);
            }
        }
    }
    assert!(bad.is_empty(), "{} rooftop pads leave their lot or budget:
{}", bad.len(), bad.join("
"));
    eprintln!("rooftop decks: {drawn} of {tried}; no room on {}", misses.len());
    assert!(drawn * 10 >= tried * 8, "{drawn} of {tried} towers drew a deck; missed {misses:?}");
    // The pick: a flagged tower always gets a deck-carrying style.
    let lots = many_lots(LandUse::Residential);
    for (li, lot) in lots.iter().enumerate().take(30) {
        for lu in [LandUse::Residential, LandUse::Commercial] {
            let s = choose_style(lot, lu, 14, Tier::High, 50 + li as u64, &rules, &Extras { rooftop_pad: true, ..Extras::default() });
            assert!(s.pad_capable(), "{lu:?} lot {li} picked {s:?}");
        }
    }
    // Vertiports draw a pad per slot where the lot has room, at the deck height.
    for tier in Tier::ALL {
        let lot = &lots[0];
        let g = generate_building(lot, LandUse::Civic, 1, tier, 1.0, 5, &rules, &pal, &Extras { service: Some(nd_sim::ServiceKind::Vertiport), ..Extras::default() });
        assert!(!g.pads.is_empty(), "{tier:?} vertiport has pads");
        assert!(g.pads.len() <= nd_sim::air::vertiport_slots(tier) as usize);
        let deck = nd_sim::air::vertiport_deck(tier);
        assert!(g.pads.iter().all(|p| (p.y - deck).abs() < 0.6), "{tier:?} pads at the deck height {deck}: {:?}", g.pads);
    }
}

/// The variety styles change form with height: a tall site draws a
/// taller building than a low one, and the glass castle ends in
/// crystals, not a needle (its top is broad).
#[test]
fn styles_change_form_with_height() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Residential);
    let lot = lots.iter().max_by(|a, b| polygon_area(&a.polygon).abs().total_cmp(&polygon_area(&b.polygon).abs())).unwrap();
    let top = |g: &Geometry| g.iter().filter(|(s, _)| *s != Surface::Glow && *s != Surface::Matte).flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0f32, f32::max);
    for style in [Style::WalledCity, Style::PencilTower, Style::TwinSlab, Style::Megastructure, Style::GlassTerraces, Style::CapsuleHotel, Style::HillsideSteps, Style::NeonTower, Style::Fortress] {
        let low = generate_styled(lot, LandUse::Residential, 3, Tier::Mid, 0.8, 9, style, &rules, &pal);
        let high = generate_styled(lot, LandUse::Residential, 16, Tier::Mid, 0.8, 9, style, &rules, &pal);
        assert!(top(&high) > top(&low) * 1.6, "{style:?}: 16 floors ({:.0} m) should rise well above 3 ({:.0} m)", top(&high), top(&low));
    }
    // No spire: within the top 15% of the glass castle's height there is
    // still a crystal at least a few metres across.
    let g = generate_styled(lot, LandUse::Residential, 16, Tier::High, 1.0, 4, Style::Fortress, &rules, &pal);
    let h = top(&g);
    let crown: Vec<Vec2> = g.get(Surface::Glass).positions.iter().filter(|p| p[1] > h * 0.85).map(|p| Vec2::new(p[0], p[2])).collect();
    let (lo, hi) = parts::bounds(&crown);
    assert!((hi - lo).min_element() > 3.0, "the glass castle should not taper to a point: crown {:?}", hi - lo);
}

/// Cheap buildings use the weathered materials, smart ones do not.
#[test]
fn low_value_buildings_are_weathered() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Residential);
    let worn = |g: &Geometry| g.iter().filter(|(s, _)| s.is_worn()).count();
    let low = generate_styled(&lots[0], LandUse::Residential, 4, Tier::Low, 0.5, 3, Style::Tenement, &rules, &pal);
    let high = generate_styled(&lots[0], LandUse::Residential, 4, Tier::High, 1.0, 3, Style::Tenement, &rules, &pal);
    assert!(worn(&low) > 0 && low.get(Surface::Brick).is_empty(), "a low-tier tenement should be weathered brick");
    assert_eq!(worn(&high), 0, "a well-kept high-tier building stays clean");
}

#[test]
fn style_weights_respect_land_use_and_tier() {
    let rules = BuildingRules::default();
    let mut rng = rng_for(1, 2);
    for _ in 0..50 {
        let s = rules.pick_style(LandUse::Industrial, Tier::Low, &mut rng);
        assert!(matches!(s, Style::Junkyard | Style::RustyWarehouse | Style::Workshops));
        let s = rules.pick_style(LandUse::Industrial, Tier::High, &mut rng);
        assert!(matches!(s, Style::Datacenter | Style::Depot | Style::FabPlant));
    }
}

/// The same inputs draw the same building, byte for byte: the renderer
/// keys caches on (lot, seed) and a save must look the same on reload.
#[test]
fn generation_is_deterministic() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Commercial);
    for (li, lot) in lots.iter().take(6).enumerate() {
        for style in [Style::Shophouse, Style::Stacks, Style::Junkyard, Style::Plaza, Style::Crystal] {
            let a = generate_styled(lot, LandUse::Commercial, 5, Tier::Mid, 0.6, 99 + li as u64, style, &rules, &pal);
            let b = generate_styled(lot, LandUse::Commercial, 5, Tier::Mid, 0.6, 99 + li as u64, style, &rules, &pal);
            assert!(a == b, "{style:?} on lot {li} differs between two runs");
        }
        let extras = Extras { powered: 0.4, ..Extras::default() };
        let a = generate_building(lot, LandUse::Residential, 7, Tier::Low, 0.5, 3 + li as u64, &rules, &pal, &extras);
        let b = generate_building(lot, LandUse::Residential, 7, Tier::Low, 0.5, 3 + li as u64, &rules, &pal, &extras);
        assert!(a == b, "generate_building on lot {li} differs between two runs");
    }
}

/// A truck lot draws more lorries the fuller the sim says it is.
#[test]
fn a_truck_lot_shows_its_fleet() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Industrial);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let tris = |fleet: f32| {
        let e = Extras { business: Some(nd_sim::BusinessKind::FleetLot), fleet, ..Extras::default() };
        generate_building(lot, LandUse::Industrial, 1, Tier::Low, 0.8, 9, &rules, &pal, &e).triangle_count()
    };
    assert!(tris(1.0) > tris(0.0) + 200, "{} vs {}", tris(1.0), tris(0.0));
}

#[test]
fn enum_tables_match_their_indices() {
    for (i, s) in Surface::ALL.iter().enumerate() {
        assert_eq!(s.index(), i, "{s:?}");
    }
    for (i, s) in Style::ALL.iter().enumerate() {
        assert_eq!(s.index(), i, "{s:?}");
    }
    assert_eq!(Geometry::default().parts.len(), Surface::ALL.len());
}

/// Rule files may hold chances above one; nothing downstream may panic.
#[test]
fn out_of_range_rules_are_clamped() {
    let mut rules = BuildingRules::default();
    rules.commercial.sign_chance = 7.0;
    rules.entertainment.vertical_sign_chance = f32::NAN;
    rules.tiers[0].lit_chance = 3.0;
    rules.tiers[1].window_colors.clear();
    rules.validate();
    assert_eq!(rules.commercial.sign_chance, 1.0);
    assert_eq!(rules.entertainment.vertical_sign_chance, 0.0);
    assert_eq!(rules.tiers[0].lit_chance, 1.0);
    assert!(!rules.tiers[1].window_colors.is_empty());
    // Even without validate() the generators clamp at the point of use.
    let mut raw = BuildingRules::default();
    raw.tiers[2].lit_chance = 4.0;
    raw.commercial.sign_chance = 2.0;
    let pal = Palette::default();
    let lots = many_lots(LandUse::Commercial);
    for style in [Style::Shophouse, Style::RetailBlock, Style::Tenement] {
        let g = generate_styled(&lots[0], LandUse::Commercial, 5, Tier::High, 0.3, 1, style, &raw, &pal);
        assert!(g.triangle_count() > 0);
    }
}

/// Extras change the look without breaking the lot: brown-outs, car
/// park occupancy, a bus depot, a planned multi-lot park and a real
/// railway link on either side of the track.
#[test]
fn extras_paths_stay_on_their_lot() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Commercial);
    let lot = &lots[0];
    // Brown-out: fewer lit windows than full power, same footprint.
    let lit = |g: &Geometry| g.get(Surface::Glow).indices.len();
    let bright = generate_building(lot, LandUse::Residential, 8, Tier::Mid, 0.9, 5, &rules, &pal, &Extras::default());
    let dim = generate_building(lot, LandUse::Residential, 8, Tier::Mid, 0.9, 5, &rules, &pal, &Extras { powered: 0.1, ..Extras::default() });
    assert!(lit(&dim) < lit(&bright), "a brown-out should put windows out ({} vs {})", lit(&dim), lit(&bright));
    for g in [&bright, &dim] {
        check_mesh(g, "powered");
        assert!(extent(g, lot, None).0 <= 1.0);
    }
    // Occupancy lighting: nearly every window becomes a marked light over
    // glass, ranked so the renderer can switch them by share.
    let dynamic = generate_building(lot, LandUse::Residential, 8, Tier::Mid, 0.9, 5, &rules, &pal, &Extras { dynamic_lights: true, ..Extras::default() });
    check_mesh(&dynamic, "dynamic lights");
    let marks: Vec<f32> = dynamic.get(Surface::Glow).colors.iter().map(|c| c[3]).filter(|a| *a >= WINDOW_LIGHT_MARK).collect();
    assert!(marks.len() >= 4 * lit(&bright) / 6, "most windows are switchable lights: {} marked vertices", marks.len());
    assert!(marks.iter().all(|a| *a < WINDOW_LIGHT_MARK + 1.0), "ranks stay in 0..1");
    let ranks: std::collections::HashSet<u32> = marks.iter().map(|a| ((a - WINDOW_LIGHT_MARK) * 1000.0) as u32).collect();
    assert!(ranks.len() > 10, "windows get spread-out ranks, got {}", ranks.len());
    assert!(dynamic.get(Surface::Glass).positions.len() > bright.get(Surface::Glass).positions.len(), "glass behind every switchable light");
    assert!(dynamic.get(Surface::Glow).colors.iter().any(|c| c[3] == 1.0) || dynamic.get(Surface::Glow).colors.iter().all(|c| c[3] >= WINDOW_LIGHT_MARK), "other glow untouched");
    // Parking: a full lot has more car than an empty one.
    let empty = generate_building(lot, LandUse::Commercial, 1, Tier::Low, 0.8, 5, &rules, &pal, &Extras { parking: Some(0.0), ..Extras::default() });
    let full = generate_building(lot, LandUse::Commercial, 1, Tier::Low, 0.8, 5, &rules, &pal, &Extras { parking: Some(1.0), ..Extras::default() });
    assert!(full.triangle_count() > empty.triangle_count() + 100, "cars should show up in a full car park");
    let deck = generate_building(lot, LandUse::Commercial, 4, Tier::Mid, 0.8, 5, &rules, &pal, &Extras { parking: Some(0.7), ..Extras::default() });
    for g in [&empty, &full, &deck] {
        check_mesh(g, "parking");
        let (over, _, low, culprit) = extent(g, lot, None);
        assert!(over <= 1.0 && low >= -0.3, "parking leaves its lot: {over:.1} m / {low:.1}: {culprit}");
    }
    // Services and attractions, every tier, drawn through their extras.
    for kind in nd_sim::services::ServiceKind::ALL {
        for tier in Tier::ALL {
            let g = generate_building(lot, LandUse::Civic, 1, tier, 0.9, 9, &rules, &pal, &Extras { service: Some(kind), ..Extras::default() });
            check_mesh(&g, "service");
            let (over, _, low, culprit) = extent(&g, lot, None);
            assert!(g.triangle_count() > 50 && over <= 1.0 && low >= -0.3, "{kind:?} {tier:?}: {over:.1} m / {low:.1}: {culprit}");
        }
    }
    // Depot.
    let depot = generate_building(lot, LandUse::Civic, 2, Tier::Mid, 0.8, 5, &rules, &pal, &Extras { depot: true, ..Extras::default() });
    check_mesh(&depot, "depot");
    assert!(extent(&depot, lot, None).0 <= 1.0);

    // A real park plan over several adjoining lots, drawn lot by lot.
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-400.0, -40.0), Vec2::new(400.0, -40.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-400.0, 200.0), Vec2::new(400.0, 200.0)], 1, 1);
    roads.add_polyline(&[Vec2::new(-120.0, -300.0), Vec2::new(60.0, 300.0)], 1, 1);
    let zone = Zone { polygon: vec![Vec2::new(-200.0, -20.0), Vec2::new(200.0, -20.0), Vec2::new(200.0, 180.0), Vec2::new(-200.0, 180.0)], land_use: LandUse::Park };
    let mut park_lots = SlotMap::with_key();
    generate_lots(ZoneId::default(), &zone, &roads, &mut park_lots, &[]);
    let mut lv = nd_sim::land_value::LandValue::new(400.0, 50.0);
    for v in &mut lv.values {
        *v = 0.8;
    }
    nd_sim::park::plan_parks(&mut park_lots, &lv);
    let planned: Vec<&Lot> = park_lots.values().filter(|l| l.usable() && l.park.is_some()).collect();
    assert!(planned.iter().any(|l| l.park.as_ref().unwrap().cluster_lots >= 2), "the park zone should plan at least one multi-lot park");
    assert!(planned.iter().any(|l| !l.park.as_ref().unwrap().shared_edges.is_empty()), "adjoining park lots should share an edge");
    let mut drawn = 0;
    for lot in planned.iter().copied() {
        let layout = lot.park.as_ref().unwrap();
        let g = generate_building(lot, LandUse::Park, 1, layout.tier, 1.0, 11, &rules, &pal, &Extras { park: Some(layout), ..Extras::default() });
        check_mesh(&g, "park");
        let (_, _, low, _) = extent(&g, lot, None);
        // A park of several lots is one park: a tree by a seam may lean
        // over the next lot of it, but nothing may leave the park.
        let (mut over, mut culprit) = (0.0f32, String::new());
        for (surface, m) in g.iter() {
            for p in &m.positions {
                let q = Vec2::new(p[0], p[2]);
                // [r8-parks] The park is every lot of it, its backland too.
                let d = park_lots.values().filter(|l| l.park.is_some()).map(|l| outside_by(q, l)).fold(f32::MAX, f32::min);
                if d > over {
                    over = d;
                    culprit = format!("{surface:?} at ({:.1}, {:.1}) y {:.1}", q.x, q.y, p[1]);
                }
            }
        }
        assert!(over <= 1.0 && low >= -0.3, "park lot ({} lots, tier {:?}) leaves its park: {over:.1} m / {low:.1}: {culprit}", layout.cluster_lots, layout.tier);
        drawn += 1;
    }
    assert!(drawn > 3);

    // A real railway link along the back of the lot, on both sides of
    // the track, for the station and the yard.
    for kind in [RailFacility::Station, RailFacility::FreightYard] {
        for side in [1.0f32, -1.0] {
            for (li, lot) in lots.iter().take(12).enumerate() {
                let a = lot.corners[3];
                let b = lot.corners[2];
                let d = (b - a).normalize_or_zero();
                // `out` must point from the track towards the lot, so pick the
                // platform direction that makes perp(along) * side do that.
                let along = if Vec2::new(-d.y, d.x).dot(lot.front_dir) * side > 0.0 { d } else { -d };
                let centre = (a + b) * 0.5 - lot.front_dir * 4.0;
                let half = (a.distance(b) * 0.45).min(40.0);
                let link = RailLink { kind, segment: nd_sim::SegmentId(0), platform: [centre - along * half, centre + along * half], side, rail_connected: true, road_connected: true, walk_connected: true, double: false, far_platform: false, loading: None, island_ease: [0.0; 2] };
                let g = generate_building(lot, LandUse::Industrial, 2, Tier::Mid, 0.8, 5 + li as u64, &rules, &pal, &Extras { rail: Some(&link), ..Extras::default() });
                check_mesh(&g, "rail");
                let (over, _, low, culprit) = extent(&g, lot, Some(&link));
                assert!(over <= 1.0 && low >= -0.3, "{kind:?} side {side} on lot {li} leaves its lot and track: {over:.1} m / {low:.1}: {culprit}");
                // The platform furniture must land on the lot's side of the track.
                let out = Vec2::new(-along.y, along.x) * side;
                let platform_side = g.get(Surface::Concrete).positions.iter().filter(|p| (Vec2::new(p[0], p[2]) - centre).dot(out) > 0.5).count();
                let far_side = g.get(Surface::Concrete).positions.iter().filter(|p| (Vec2::new(p[0], p[2]) - centre).dot(out) < -8.0).count();
                assert!(platform_side > far_side, "{kind:?} side {side} on lot {li} built across the track");
            }
        }
    }
}

/// A bare context on a lot, for driving one part generator directly.
fn ctx_on<'a>(lot: &Lot, rules: &'a BuildingRules, pal: &'a Palette, tier: Tier, wear: f32) -> Ctx<'a> {
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(tier), palette: pal };
    Ctx::new(lot, Style::Stacks, LandUse::Residential, 3, tier, 1.0 - wear, 1, finish, &Extras::default())
}

/// Triangles per shipping container and per Stacks building, printed
/// for the record (run with --nocapture). Every unit stays within its
/// budget, worn places spend more of it on rust and dents.
#[test]
fn container_triangle_counts() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Residential);
    let mut counts = Vec::new();
    let mut by_wear = Vec::new();
    for (i, (wear, tier)) in [(0.0f32, Tier::High), (0.3, Tier::Mid), (0.6, Tier::Low), (1.0, Tier::Low)].iter().enumerate() {
        let c = ctx_on(&lots[0], &rules, &pal, *tier, *wear);
        let mut rng = rng_for(5, i as u64);
        let mut sum = 0;
        for k in 0..60 {
            let mut g = Geometry::default();
            parts::container_unit(&mut g, &c, &mut rng, 0.0, 0.0, 0.0, if k % 3 == 0 { 12.1 } else { 6.05 }, 2.44, 2.6, (k % 3) as f32 * 2.6, pal.container(k));
            check_mesh(&g, "container");
            assert!(g.triangle_count() <= parts::CONTAINER_TRIS, "a container spent {} triangles", g.triangle_count());
            counts.push(g.triangle_count());
            sum += g.triangle_count();
        }
        by_wear.push(sum);
    }
    assert!(by_wear[3] > by_wear[0], "worn containers should carry more rust and dents: {by_wear:?}");
    let (lo, hi) = (*counts.iter().min().unwrap(), *counts.iter().max().unwrap());
    let avg = counts.iter().sum::<usize>() as f32 / counts.len() as f32;
    let stacks: Vec<usize> = lots.iter().take(40).enumerate().map(|(li, lot)| generate_styled(lot, LandUse::Residential, 3, Tier::Low, 0.5, 11 + li as u64, Style::Stacks, &rules, &pal).triangle_count()).collect();
    let savg = stacks.iter().sum::<usize>() as f32 / stacks.len() as f32;
    eprintln!("container tris: min {lo} avg {avg:.1} max {hi}; Stacks building avg {savg:.0} (max {})", stacks.iter().max().unwrap());
}

/// Units painted from the same palette entry come out different (paint
/// jitter, fading, livery, wear), and the same seed draws the same unit.
#[test]
fn containers_vary_per_unit_deterministically() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Residential);
    let c = ctx_on(&lots[0], &rules, &pal, Tier::Low, 0.5);
    let draw = |seed: u64| {
        let mut g = Geometry::default();
        let mut rng = rng_for(seed, 77);
        parts::container_unit(&mut g, &c, &mut rng, 0.0, 0.0, 0.0, 6.05, 2.44, 2.6, 0.0, pal.container(0));
        g
    };
    let mut paints: Vec<[u32; 3]> = Vec::new();
    let mut shapes: Vec<usize> = Vec::new();
    for seed in 0..40 {
        let g = draw(seed);
        assert!(g == draw(seed), "seed {seed} draws a different container twice");
        let sheet = g.get(Surface::Container);
        // The first sheet vertex carries the unit's body paint.
        let p = sheet.colors[0];
        let key = [(p[0] * 1000.0) as u32, (p[1] * 1000.0) as u32, (p[2] * 1000.0) as u32];
        if !paints.contains(&key) {
            paints.push(key);
        }
        if !shapes.contains(&g.triangle_count()) {
            shapes.push(g.triangle_count());
        }
        // Walls, roof and the decals painted on them all use the sheet.
        assert!(sheet.indices.len() / 3 >= 10, "the corrugated sheet covers walls, ends and roof");
    }
    assert!(paints.len() >= 35, "only {} distinct paints in 40 units", paints.len());
    assert!(shapes.len() >= 3, "livery and wear should vary the details: {shapes:?}");
}

/// A prop is an I-beam: two flanges and a web (two faces each, 12 rust
/// triangles), 0.2 m square in plan around its point, on a base plate
/// and a concrete pad on the ground, under a cap plate at the top.
#[test]
fn supports_are_ibeams_and_stay_put() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Residential);
    let c = ctx_on(&lots[0], &rules, &pal, Tier::Low, 0.5);
    let mut rng = rng_for(3, 3);
    let p = Vec2::new(1.0, -2.0);
    for (base, on_ground) in [(0.0f32, true), (2.6, false)] {
        let mut g = Geometry::default();
        parts::ibeam_support(&mut g, &c, &mut rng, p, 0.4, base, base + 2.6, on_ground);
        check_mesh(&g, "prop");
        let steel = g.get(Surface::Rust);
        assert_eq!(steel.indices.len() / 3, 12, "two flanges and a web, two faces each");
        let w = c.frame.to_world(p.x, p.y);
        let half = parts::IBEAM_FLANGE * 0.5 * std::f32::consts::SQRT_2 + 1e-3;
        assert!(steel.positions.iter().all(|q| Vec2::new(q[0], q[2]).distance(w) <= half), "the beam stays within its section");
        // The web is thinner than the flanges: some rust vertices sit
        // close to the beam's axis plane, others out at the flange tips.
        let a = c.frame.yaw() + 0.4;
        let axis = Vec2::new(a.cos(), a.sin());
        let xs: Vec<f32> = steel.positions.iter().map(|q| (Vec2::new(q[0], q[2]) - w).dot(axis).abs()).collect();
        assert!(xs.iter().any(|x| *x < 0.02) && xs.iter().any(|x| *x > 0.09), "an I section: {xs:?}");
        assert_eq!(!g.get(Surface::Concrete).is_empty(), on_ground, "a pad only on the ground");
        let all = g.iter().flat_map(|(_, m)| m.positions.iter()).map(|q| q[1]);
        let (lo, hi) = all.fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        assert!(lo >= base - 1e-3 && hi <= base + 2.6 + 1e-3, "the prop fills the gap and no more: {lo}..{hi}");
        assert!(g.iter().flat_map(|(_, m)| m.positions.iter()).all(|q| Vec2::new(q[0], q[2]).distance(w) <= 0.45), "plates and pad stay round the prop");
    }
    // Stacks draw them, on their lots.
    let mut props = 0;
    for (li, lot) in lots.iter().take(30).enumerate() {
        let g = generate_styled(lot, LandUse::Residential, 4, Tier::Low, 0.4, 21 + li as u64, Style::Stacks, &rules, &pal);
        props += g.get(Surface::Rust).indices.len() / 3;
        for q in &g.get(Surface::Rust).positions {
            assert!(outside_by(Vec2::new(q[0], q[2]), lot) <= 1.0 && q[1] >= -0.01, "lot {li}: a prop outside its lot at {q:?}");
        }
    }
    assert!(props >= 20 * 5, "stacks should stand on I-beam props ({props} rust triangles)");
}

/// [w1-render] A megacorp HQ on a needle tower carries its crown big
/// enough to read against the tower: the logo screens over the top are a
/// fair share of the height, not the 14 m cap of a slab's roof.
#[test]
fn hq_crown_reads_on_a_needle_tower() {
    use super::sweep_tests::{hq, lot_of, rect};
    let lot = lot_of(&rect(110.0, 110.0), 0.0, Vec2::ZERO);
    for height in [320.0f32, 600.0] {
        let tower = nd_sim::towers::Tower { height, design: nd_sim::towers::TowerDesign::Needle, seed: 5, started_day: 0, topped_out_day: Some(1), record_bid: false };
        let extras = Extras { brand: Some(hq()), tower: Some(tower), ..Extras::default() };
        let g = generate_styled_extras(&lot, LandUse::Commercial, 150, Tier::High, 1.0, 7, Style::Supertall, &BuildingRules::default(), &Palette::default(), &extras);
        check_mesh(&g, "needle hq");
        let shaft_top = height * 0.76;
        // The screens: panels standing over the shaft's top.
        let screens: Vec<[f32; 3]> = g.get(Surface::Panel).positions.iter().copied().filter(|p| p[1] > shaft_top + 2.0 && p[1] < shaft_top + 80.0).collect();
        assert!(!screens.is_empty(), "{height} m: no crown screens");
        let (y0, y1) = screens.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        let flat: Vec<Vec2> = screens.iter().map(|p| Vec2::new(p[0], p[2])).collect();
        let (lo, hi) = parts::bounds(&flat);
        assert!(y1 - y0 >= height * 0.04, "{height} m: crown screens {:.1} m tall", y1 - y0);
        assert!((hi - lo).max_element() >= height * 0.04, "{height} m: crown screens {:?} across", hi - lo);
    }
    // A slab's roof keeps its old crown.
    assert_eq!(super::brand::crown_logo_size(60.0, 10.0, 12.0), 7.0);
}

/// [r4] (K33) The standard box the renderer puts on trains and ships is
/// the ISO size whatever its build and line, sound, and within budget; a
/// line's boxes carry its colours.
#[test]
fn the_standard_container_is_iso_sized_in_every_build() {
    let pal = Palette::default();
    for (k, look) in [parts::BoxLook::Dry, parts::BoxLook::Reefer, parts::BoxLook::Tank, parts::BoxLook::OpenTop].into_iter().enumerate() {
        for forty in [false, true] {
            for seed in 0..12u64 {
                let g = super::rail::container_geometry(forty, look, seed * 31 + k as u64, 0.4, &pal);
                check_mesh(&g, "standard container");
                assert!(g.triangle_count() <= parts::CONTAINER_TRIS_EX, "{look:?} spent {} triangles", g.triangle_count());
                let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
                for (_, m) in g.iter() {
                    for p in &m.positions {
                        lo = lo.min(glam::Vec3::from(*p));
                        hi = hi.max(glam::Vec3::from(*p));
                    }
                }
                let size = hi - lo;
                let len = if forty && look != parts::BoxLook::Tank { parts::CONTAINER_40 } else { parts::CONTAINER_20 };
                assert!((size.x - len).abs() < 0.2, "{look:?} forty {forty}: {size:?} long");
                assert!((size.z - parts::CONTAINER_W).abs() < 0.16, "{look:?}: {size:?} wide");
                assert!((size.y - parts::CONTAINER_H).abs() < 0.08 && lo.y.abs() < 0.01, "{look:?}: {size:?} high from {}", lo.y);
            }
        }
    }
}

/// [K19] A public beach stays sand whoever owns it: a campus's "plaza"
/// annex drew a lawn over the beach, its towel spots under the grass.
#[test]
fn a_beach_annexed_by_a_campus_is_still_a_beach() {
    let rules = BuildingRules::default();
    let mut lot = many_lots(LandUse::Park)[0].clone();
    lot.shore.beach = true;
    let extras = Extras { annex: Some(nd_sim::corp::Annex::Plaza), ..Extras::default() };
    assert_eq!(choose_style(&lot, LandUse::Park, 1, Tier::Mid, 3, &rules, &extras), Style::Beach);
    // And no campus lawn laid over the sand.
    let pal = Palette::default();
    let mark = nd_sim::corp::BrandMark { role: nd_sim::corp::BrandRole::Annex(nd_sim::corp::Annex::Plaza), ..super::sweep_tests::hq() };
    let branded = generate_styled_extras(&lot, LandUse::Park, 1, Tier::Mid, 1.0, 3, Style::Beach, &rules, &pal, &Extras { brand: Some(mark), ..extras });
    let plain = generate_styled_extras(&lot, LandUse::Park, 1, Tier::Mid, 1.0, 3, Style::Beach, &rules, &pal, &extras);
    assert_eq!(branded.get(Surface::Matte).positions.len(), plain.get(Surface::Matte).positions.len(), "no lawn quad on the beach");
    lot.shore.beach = false;
    assert_eq!(choose_style(&lot, LandUse::Park, 1, Tier::Mid, 3, &rules, &extras), Style::Plaza);
}

/// [r43-light] The university's quad is grass (the `Lawn` surface), not a
/// painted green slab.
#[test]
fn the_university_quad_is_grass() {
    let (rules, pal) = (BuildingRules::default(), Palette::default());
    let laid = many_lots(LandUse::Civic).iter().any(|lot| {
        let g = generate_styled_extras(lot, LandUse::Civic, 3, Tier::Mid, 1.0, 3, Style::University, &rules, &pal, &Extras::default());
        !g.get(Surface::Lawn).positions.is_empty()
    });
    assert!(laid);
}

/// [K39] A Capsule building goes up in its own shape: half way through,
/// the site already shows the finished building's own painted shell (cut
/// at the work's height), not a box of bare concrete.
#[test]
fn capsule_sites_rise_in_their_own_shape() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = many_lots(LandUse::Residential)[0].clone();
    let ex = |construction| Extras { look: Some(nd_sim::districts::Look::Capsule), construction, ..Extras::default() };
    for style in [Style::DomeHouse, Style::CapsuleTower, Style::SaucerStack] {
        let done = generate_styled_extras(&lot, LandUse::Residential, 12, Tier::Mid, 1.0, 21, style, &rules, &pal, &ex(None));
        let site = generate_styled_extras(&lot, LandUse::Residential, 12, Tier::Mid, 1.0, 21, style, &rules, &pal, &ex(Some(0.5)));
        let full = done.get(Surface::Matte).positions.iter().map(|p| p[1]).fold(0.0f32, f32::max);
        // The shell's own vertices (not a concrete box): most of the site's
        // painted vertices are the finished building's, and they stand part
        // of the way up.
        let finished: std::collections::HashSet<[u32; 3]> = done.get(Surface::Matte).positions.iter().map(|p| p.map(f32::to_bits)).collect();
        let half = site.get(Surface::Matte).positions.iter().filter(|p| finished.contains(&p.map(f32::to_bits))).map(|p| p[1]).fold(0.0f32, f32::max);
        assert!(half > full * 0.15 && half < full * 0.8, "{style:?}: the painted shell stands {half:.1} m of {full:.1} m half way");
        let shared = site.get(Surface::Matte).positions.iter().filter(|p| finished.contains(&p.map(f32::to_bits))).count();
        assert!(shared > 100, "{style:?}: only {shared} of the building's own painted vertices on the site");
    }
}


/// [K34] A record's box for the tests: line, size, wear and marks.
fn test_box(c: &mut nd_sim::containers::Containers, line: u8, serial: u32, forty: bool, years: i32) -> nd_sim::containers::BoxId {
    use nd_sim::containers::*;
    c.boxes.insert(BoxRec { line, serial, forty, kind: nd_sim::rail::BoxKind::Dry, origin: 3, built: -365 * years, knocks: (years * 5) as u16, owner: Owner::Line, at: Where::Train, goods: None, since: 0, visits: 1, log: Vec::new(), export: Vec::new(), bound_out: false, slot: None, kept_for: None })
}

/// [r8] Harvey: "white should not be the color under super faded, muted is
/// what they tend to look like with more rust on the corners and edges".
/// An old box of a line is darker and greyer in its own colour than a young
/// one, never paler, and carries more rust.
#[test]
fn an_old_box_goes_dark_and_rusty_not_white() {
    let pal = Palette::default();
    let mut c = nd_sim::containers::Containers::default();
    for line in 0..10u8 {
        let young = test_box(&mut c, line, 1000 + line as u32, true, 1);
        let old = test_box(&mut c, line, 2000 + line as u32, true, 19);
        let (fy, fo) = (c.boxes[young].face(young, 0), c.boxes[old].face(old, 0));
        let gy = crate::buildings::rail::real_box_geometry(&fy, false, &pal);
        let go = crate::buildings::rail::real_box_geometry(&fo, false, &pal);
        let lum = |g: &Geometry| {
            let m = g.get(Surface::Container);
            let n = m.colors.len().max(1) as f32;
            m.colors.iter().map(|c| 0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]).sum::<f32>() / n
        };
        let (ly, lo) = (lum(&gy), lum(&go));
        assert!(lo < ly, "line {line}: an old box is darker, not faded white ({lo} vs {ly})");
        let rusty = |g: &Geometry| g.get(Surface::Container).colors.iter().filter(|c| c[0] > c[2] * 1.6 && c[0] > 0.12 && c[1] < c[0] * 0.8).count();
        assert!(rusty(&go) > rusty(&gy), "line {line}: rust at the corners and edges");
    }
}

/// [r8] The port, the container yards and the freight yards paint lorry
/// bays where their real boxes stand, and hand them over.
#[test]
fn depots_with_real_boxes_paint_lorry_bays() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Industrial);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    for style in [Style::ContainerYard, Style::ShippingPort] {
        let real = Extras { real_boxes: true, ..Extras::default() };
        let g = generate_styled_extras(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal, &real);
        let bays: Vec<_> = g.box_slots.iter().filter(|s| s.tier == crate::BAY_TIER).collect();
        assert!(!bays.is_empty(), "{style:?}: lorry bays");
        for b in &bays {
            assert!(b.at.is_finite() && b.yaw.is_finite());
        }
        let plain = generate_styled(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal);
        assert!(plain.box_slots.iter().all(|s| crate::buildings::parts::is_stack_tier(s.tier)), "{style:?}: none without real boxes");
    }
}

/// [K34] A real box drawn with its number carries the number's strokes on
/// top of the box, within a sane budget; worn, it shows more marks.
#[test]
fn a_real_box_carries_its_number_and_its_wear() {
    let pal = Palette::default();
    let mut c = nd_sim::containers::Containers::default();
    let young = test_box(&mut c, 0, 482913, false, 1);
    let old = test_box(&mut c, 4, 77, true, 19);
    let fy = c.boxes[young].face(young, 0);
    let fo = c.boxes[old].face(old, 0);
    let bare = crate::buildings::rail::real_box_geometry(&fy, false, &pal);
    let numbered = crate::buildings::rail::real_box_geometry(&fy, true, &pal);
    check_mesh(&numbered, "numbered box");
    let (tb, tn) = (bare.triangle_count(), numbered.triangle_count());
    assert!(tn > tb + 60, "the number adds strokes: {tb} -> {tn}");
    assert!(tn < 900, "a numbered box stays affordable: {tn} triangles");
    let worn = crate::buildings::rail::real_box_geometry(&fo, false, &pal);
    assert!(fo.wear > fy.wear + 0.3 && worn.triangle_count() > tb, "an old box shows more wear: {} vs {tb}", worn.triangle_count());
    assert!(!crate::buildings::rail::box_number_mesh(&fy).positions.is_empty());
}

/// [r19-flagsR] (Harvey's flag FL20: a box close up had detached bits) A
/// real box's corner posts are solid: every corner of the box, seen from
/// any side, has steel standing out to its outer corner (no flat card
/// floating off the sheet with nothing behind it), within the budget.
#[test]
fn a_real_box_has_solid_corner_posts() {
    let pal = Palette::default();
    let mut c = nd_sim::containers::Containers::default();
    for (serial, forty) in [(11u32, false), (12, true)] {
        let id = test_box(&mut c, 2, serial, forty, 4);
        let face = c.boxes[id].face(id, 0);
        let g = crate::buildings::rail::real_box_geometry(&face, false, &pal);
        check_mesh(&g, "real box");
        assert!(g.triangle_count() <= 260, "a real box stays affordable: {}", g.triangle_count());
        let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
        for (_, m) in g.iter() {
            for p in &m.positions {
                lo = lo.min(glam::Vec3::from(*p));
                hi = hi.max(glam::Vec3::from(*p));
            }
        }
        // At each outer corner, a face of a post looking out along x and
        // one looking out along z (both sides of the corner closed).
        let m = g.get(Surface::Matte);
        for (cx, cz) in [(lo.x, lo.z), (lo.x, hi.z), (hi.x, lo.z), (hi.x, hi.z)] {
            let near = |p: &[f32; 3]| (p[0] - cx).abs() < 0.012 && (p[2] - cz).abs() < 0.012;
            let n = m.positions.iter().zip(&m.normals).filter(|(p, _)| near(p)).map(|(_, n)| (n[0].abs() > 0.9, n[2].abs() > 0.9)).fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1));
            assert!(n.0 && n.1, "forty {forty}: corner ({cx}, {cz}) has a solid post");
        }
    }
}

/// [K34] A Stacks home a stack developer built is drawn as the Stacks, from
/// its own boxes: every unit is one of them (no trailers, no stand-ins).
#[test]
fn a_box_home_is_built_from_its_boxes() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Residential);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let mut c = nd_sim::containers::Containers::default();
    let ids: Vec<_> = (0..12).map(|k| test_box(&mut c, (k % 10) as u8, 1000 + k, k % 3 == 0, (k % 15) as i32)).collect();
    let home = nd_sim::BuildingId::default();
    c.homes.insert(home, nd_sim::containers::BoxHome { want: 12, boxes: ids.clone(), done: true });
    let extras = Extras { boxes_of: Some((&c, home, 0)), ..Extras::default() };
    let style = choose_style(lot, LandUse::Residential, 3, Tier::Mid, 7, &rules, &extras);
    assert_eq!(style, Style::Stacks, "a box home is the Stacks whatever its tier");
    let g = generate_building(lot, LandUse::Residential, 3, Tier::Low, 0.5, 7, &rules, &pal, &extras);
    check_mesh(&g, "box home");
    let plain = generate_styled(lot, LandUse::Residential, 3, Tier::Low, 0.5, 7, Style::Stacks, &rules, &pal);
    assert!(g.triangle_count() > plain.triangle_count() / 2, "drawn: {} vs {}", g.triangle_count(), plain.triangle_count());
    assert!(g.triangle_count() < 60_000, "{}", g.triangle_count());
}

/// [K34] A depot whose boxes are real leaves its stacks out and hands the
/// renderer their slots instead.
#[test]
fn a_depot_with_real_boxes_hands_over_its_slots() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Industrial);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    for style in [Style::ContainerYard, Style::Depot, Style::Junkyard, Style::ShippingPort] {
        let real = Extras { real_boxes: true, ..Extras::default() };
        let g = generate_styled_extras(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal, &real);
        let plain = generate_styled(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal);
        assert!(plain.box_slots.is_empty(), "{style:?}: no slots without real boxes");
        if style != Style::ShippingPort {
            assert!(!g.box_slots.is_empty(), "{style:?}: slots for its boxes");
            assert!(g.get(Surface::Container).indices.len() < plain.get(Surface::Container).indices.len() || style == Style::Junkyard, "{style:?}: its own stacks left out");
        }
        for s in &g.box_slots {
            assert!(s.at.is_finite() && s.yaw.is_finite());
        }
    }
}

/// [r10-port-boxes] Two drawn boxes (floor centre, yaw, length) overlap by
/// more than 5 cm every way.
fn boxes_overlap(a: (Vec3, f32, f32), b: (Vec3, f32, f32)) -> bool {
    if (a.0.y - b.0.y).abs() > crate::CONTAINER_H - 0.05 {
        return false;
    }
    let axes = |yaw: f32| (Vec2::new(yaw.cos(), yaw.sin()), Vec2::new(-yaw.sin(), yaw.cos()));
    let (a0, a1) = axes(a.1);
    let (b0, b1) = axes(b.1);
    let d = Vec2::new(b.0.x - a.0.x, b.0.z - a.0.z);
    let (ha, hb) = (Vec2::new(a.2 * 0.5 - 0.05, crate::CONTAINER_W * 0.5 - 0.05), Vec2::new(b.2 * 0.5 - 0.05, crate::CONTAINER_W * 0.5 - 0.05));
    [a0, a1, b0, b1].iter().all(|&ax| d.dot(ax).abs() < ha.x * a0.dot(ax).abs() + ha.y * a1.dot(ax).abs() + hb.x * b0.dot(ax).abs() + hb.y * b1.dot(ax).abs())
}

/// [r10-port-boxes] (Harvey flag, day 80: boxes flickering inside one
/// another at the port) Every depot style's slots are apart, and its boxes
/// stood in the places the sim gives them (twenty- and forty-footers mixed,
/// boxes lifted out and set down in any order) never overlap, never hang
/// in the air, and a box that stays keeps its spot when others leave.
#[test]
fn boxes_stood_in_their_places_never_overlap() {
    use crate::buildings::parts::stand_boxes;
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Industrial);
    let mut lots: Vec<_> = lots.iter().collect();
    lots.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let mut cases: Vec<(String, Vec<BoxSlot>)> = Vec::new();
    for lot in lots.iter().take(4) {
        for style in [Style::ContainerYard, Style::Depot, Style::Junkyard, Style::ShippingPort] {
            let real = Extras { real_boxes: true, ..Extras::default() };
            let g = generate_styled_extras(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal, &real);
            cases.push((format!("{style:?} on {:.0} m2", lot.area()), g.box_slots.iter().copied().filter(|s| crate::buildings::parts::is_stack_tier(s.tier)).collect()));
        }
    }
    // A freight yard's twenty-foot slots, two high.
    cases.push(("twenty-foot slots".into(), (0..12).flat_map(|k| (0..2).map(move |t| BoxSlot { at: Vec3::new(k as f32 * 6.5, t as f32 * crate::CONTAINER_H, 0.0), yaw: 0.0, tier: t, forty: false })).collect()));
    for (name, slots) in cases {
        let len = |f: bool| if f { crate::CONTAINER_40 } else { crate::CONTAINER_20 };
        for (i, a) in slots.iter().enumerate() {
            for b in &slots[i + 1..] {
                assert!(!boxes_overlap((a.at, a.yaw, len(a.forty)), (b.at, b.yaw, len(b.forty))), "{name}: slots at {} and {} overlap", a.at, b.at);
            }
        }
        // The sim's seating (`Containers::seat`): the first free cell, a
        // forty-footer the first free even pair; boxes leave at random.
        let mut boxes: Vec<(bool, Option<u16>)> = Vec::new();
        let mut h = 0x5EA7u64;
        // [r11-box-stock] The sim keeps a depot within the room its stacks
        // draw (overflow tiers counted): every box it holds is drawn.
        // (Where every slot is a twenty-footer's, a forty-footer the sim
        // seats takes two cells and is not drawn: half the room.)
        let forty_slots = slots.iter().any(|s| s.forty);
        let room = crate::buildings::parts::stack_room(&slots) / if forty_slots { 1 } else { 2 };
        for step in 0..400 {
            h = nd_sim::hash::mix(h, step);
            let held = boxes.iter().filter(|b| b.1.is_some()).count();
            if (h % 3 == 0 || held >= room) && !boxes.is_empty() {
                let k = (h as usize >> 8) % boxes.len();
                boxes[k].1 = None;
            } else {
                let forty = h & 16 == 0;
                let mut taken = std::collections::BTreeSet::new();
                for &(f, s) in &boxes {
                    if let Some(s) = s {
                        taken.insert(s);
                        if f {
                            taken.insert(s + 1);
                        }
                    }
                }
                let mut s = 0u16;
                while taken.contains(&s) || (forty && taken.contains(&(s + 1))) {
                    s += if forty { 2 } else { 1 };
                }
                boxes.push((forty, Some(s)));
            }
            let laid = stand_boxes(&boxes, &slots);
            if forty_slots {
                assert_eq!(laid.len(), boxes.iter().filter(|b| b.1.is_some()).count(), "{name} step {step}: every box held within the room ({room}) is drawn");
            }
            let vols: Vec<(Vec3, f32, f32)> = laid.iter().map(|&(k, at, yaw)| (at, yaw, len(boxes[k].0))).collect();
            for i in 0..vols.len() {
                for j in i + 1..vols.len() {
                    assert!(!boxes_overlap(vols[i], vols[j]), "{name} step {step}: boxes {} and {} overlap at {} / {}", laid[i].0, laid[j].0, vols[i].0, vols[j].0);
                }
                // Standing on the ground or on another box.
                let ground = slots.iter().filter(|s| s.tier == 0).map(|s| s.at.y).fold(f32::INFINITY, f32::min);
                if vols[i].0.y > ground + 0.5 {
                    let under = (vols[i].0 - Vec3::Y * crate::CONTAINER_H, vols[i].1, vols[i].2);
                    assert!(vols.iter().any(|v| boxes_overlap(*v, under)), "{name} step {step}: box {} in the air at {}", laid[i].0, vols[i].0);
                }
            }
            // A box that stays where it is keeps its spot when one leaves.
            if step % 7 == 0 {
                if let Some(k) = (0..boxes.len()).rev().find(|k| boxes[*k].1.is_some() && laid.iter().any(|x| x.0 == *k)) {
                    let mut fewer = boxes.clone();
                    fewer[k].1 = None;
                    let again = stand_boxes(&fewer, &slots);
                    let gone_cells: Vec<_> = laid.iter().filter(|x| x.0 != k).filter(|x| !again.iter().any(|y| y.0 == x.0 && y.1.distance(x.1) < 0.01)).collect();
                    // Only boxes resting on the one taken out may settle.
                    // [r25-flagsb] (PT30-15) Among forty-foot places a yard
                    // also rehandles the few boxes that would stand unsound
                    // (a forty-footer left on one twenty-footer): a bay or
                    // two of them, never the whole yard.
                    if forty_slots {
                        let hopped = gone_cells.iter().filter(|x| again.iter().find(|y| y.0 == x.0).is_some_and(|y| Vec2::new(y.1.x - x.1.x, y.1.z - x.1.z).length() > 7.0)).count();
                        assert!(hopped <= 2 * crate::buildings::parts::MAX_STACK_TIERS as usize, "{name}: {hopped} boxes changed bay when box {k} left");
                        continue;
                    }
                    for x in gone_cells {
                        let y = again.iter().find(|y| y.0 == x.0).expect("still drawn");
                        assert!(y.1.y < x.1.y - 0.5 && Vec2::new(y.1.x - x.1.x, y.1.z - x.1.z).length() < 0.01, "{name}: box {} moved sideways when box {k} left", x.0);
                    }
                }
            }
        }
    }
}

/// [r25-flagsb] (PT30-15, Harvey: "you cant put a big one on top of a single
/// little one, there needs to be two small ones and the top cant
/// cantilever") The real stacking rule, over many seeds of boxes coming
/// and going in every depot style's stacks and on a freighter's deck: each
/// box above the ground has both its ends over the ends of the boxes one
/// tier down (corner castings on corner castings), so a forty-footer
/// stands on a forty-footer or on two twenty-footers end to end, never on
/// one, a twenty-footer never on a forty-footer's roof, and nothing hangs
/// over. (A yard within a bay of full has no room to rehandle its one odd
/// twenty-footer; the rule is asserted with a bay's room to spare.)
#[test]
fn containers_stack_corner_casting_on_corner_casting() {
    use crate::buildings::parts::{is_stack_tier, lay_out_boxes, stack_room, stand_boxes, MAX_STACK_TIERS};
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Industrial);
    let mut lots: Vec<_> = lots.iter().collect();
    lots.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let mut cases: Vec<(String, Vec<BoxSlot>)> = Vec::new();
    for lot in lots.iter().take(3) {
        for style in [Style::ContainerYard, Style::Depot, Style::Junkyard, Style::ShippingPort] {
            let real = Extras { real_boxes: true, ..Extras::default() };
            let g = generate_styled_extras(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal, &real);
            let slots: Vec<BoxSlot> = g.box_slots.iter().copied().filter(|s| is_stack_tier(s.tier)).collect();
            if slots.iter().any(|s| s.forty) {
                cases.push((format!("{style:?} on {:.0} m2", lot.area()), slots));
            }
        }
    }
    // A plain block: six bays, three high as drawn.
    cases.push(("six bays".into(), (0..6).flat_map(|k| (0..3).map(move |t| BoxSlot { at: Vec3::new(0.0, t as f32 * crate::CONTAINER_H, k as f32 * 3.0), yaw: 0.0, tier: t, forty: true })).collect()));
    assert!(cases.len() >= 4, "depot styles with forty-foot places to test: {}", cases.len());
    let len = |f: bool| if f { crate::CONTAINER_40 } else { crate::CONTAINER_20 };
    // Every end of every box above the ground over an end of a box below.
    let sound = |laid: &[(usize, Vec3, f32)], forty: &dyn Fn(usize) -> bool, ground: f32| -> Result<(), String> {
        let ends = |x: &(usize, Vec3, f32)| {
            let d = Vec3::new(x.2.cos(), 0.0, x.2.sin()) * (len(forty(x.0)) * 0.5);
            [x.1 + d, x.1 - d]
        };
        for x in laid {
            if x.1.y < ground + 0.5 {
                continue;
            }
            for e in ends(x) {
                let rests = laid.iter().any(|y| (x.1.y - y.1.y - crate::CONTAINER_H).abs() < 0.05 && ends(y).iter().any(|f| Vec2::new(f.x - e.x, f.z - e.z).length() < 0.08));
                if !rests {
                    return Err(format!("the {} ft box {} at {} has an end over nothing (a corner casting on no corner casting)", if forty(x.0) { 40 } else { 20 }, x.0, x.1));
                }
            }
        }
        Ok(())
    };
    let mut checked = 0usize;
    for (name, slots) in &cases {
        let ground = slots.iter().map(|s| s.at.y).fold(f32::INFINITY, f32::min);
        let room = stack_room(slots);
        for seed in 0..24u64 {
            let mut boxes: Vec<(bool, Option<u16>)> = Vec::new();
            let mut h = 0xC0A7u64 ^ seed.wrapping_mul(0x9E37_79B9);
            for step in 0..260 {
                h = nd_sim::hash::mix(h, step);
                // Forty-foot places taken (a twenty-footer half of one).
                // (The sim keeps a depot within its room by the count of boxes.)
                let used = boxes.iter().filter(|b| b.1.is_some()).count();
                if (h % 3 == 0 || used >= room) && !boxes.is_empty() {
                    let k = (h as usize >> 8) % boxes.len();
                    boxes[k].1 = None;
                } else {
                    // (As `Containers::seat`: the first free cell, a
                    // forty-footer the first free even pair.)
                    let forty = h & 16 == 0;
                    let mut taken = std::collections::BTreeSet::new();
                    for &(f, s) in &boxes {
                        if let Some(s) = s {
                            taken.insert(s);
                            if f {
                                taken.insert(s + 1);
                            }
                        }
                    }
                    let mut s = 0u16;
                    while taken.contains(&s) || (forty && (s % 2 == 1 || taken.contains(&(s + 1)))) {
                        s += 1;
                    }
                    boxes.push((forty, Some(s)));
                }
                let used = boxes.iter().filter(|b| b.1.is_some()).count();
                let laid = stand_boxes(&boxes, slots);
                assert_eq!(laid.len(), boxes.iter().filter(|b| b.1.is_some()).count(), "{name} seed {seed} step {step}: every box is drawn");
                let top = laid.iter().map(|x| x.1.y + crate::CONTAINER_H - ground).fold(0.0f32, f32::max);
                assert!(top <= MAX_STACK_TIERS as f32 * crate::CONTAINER_H + 0.01, "{name} seed {seed} step {step}: stacked {top:.1} m high");
                if used + MAX_STACK_TIERS as usize <= room {
                    checked += 1;
                    if let Err(why) = sound(&laid, &|k| boxes[k].0, ground) {
                        panic!("{name} seed {seed} step {step} ({used} of {room} places taken): {why}");
                    }
                }
            }
        }
    }
    assert!(checked > 5000, "stacks checked: {checked}");
    // A freighter's deck (`lay_out_boxes`): forty-foot places three high.
    let deck: Vec<BoxSlot> = (0..8).flat_map(|k| (0..3).map(move |t| BoxSlot { at: Vec3::new(k as f32 * 12.7, 2.56 + t as f32 * crate::CONTAINER_H, 0.0), yaw: 0.0, tier: t, forty: true })).collect();
    for seed in 0..200u64 {
        let mut h = 0xDEC4u64 ^ seed.wrapping_mul(0x9E37_79B9);
        let n = 1 + (seed as usize % 26);
        let forty: Vec<bool> = (0..n)
            .map(|k| {
                h = nd_sim::hash::mix(h, k as u64);
                h & 3 != 0
            })
            .collect();
        let used: f32 = forty.iter().map(|f| if *f { 1.0 } else { 0.5 }).sum();
        if used + 3.0 > deck.len() as f32 {
            continue;
        }
        let laid = lay_out_boxes(&forty, &deck);
        assert_eq!(laid.len(), n, "deck seed {seed}: every box aboard is drawn");
        if let Err(why) = sound(&laid, &|k| forty[k], 2.56) {
            panic!("a freighter's deck, seed {seed}: {why}");
        }
    }
}

/// [r15-freight] (photo 2026-11-20 F2: Yard 21 and the cargo hubs drawn
/// six and seven high, a gantry's beam through the stack) Every depot
/// style's stacks, the overflow tiers of a full yard counted, stand at most
/// `MAX_STACK_TIERS` high, and their tops are under the yard cranes: the
/// straddle carrier's frame, the freight yard's runway, the gantries.
#[test]
fn depot_stacks_stay_under_the_cranes() {
    use crate::buildings::parts::{stack_room, stand_boxes, MAX_STACK_TIERS};
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Industrial);
    let top_allowed = MAX_STACK_TIERS as f32 * crate::CONTAINER_H;
    assert!(top_allowed < crate::vehicles::CARRIER_H - 1.0, "a straddle carrier clears the highest stack");
    assert!(top_allowed < crate::YARD_RUNWAY_Y - 0.5, "the freight yard's runway clears the stacks beside it");
    for lot in lots.iter() {
        for style in [Style::ContainerYard, Style::Depot, Style::Junkyard, Style::ShippingPort] {
            let real = Extras { real_boxes: true, ..Extras::default() };
            let g = generate_styled_extras(lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, style, &rules, &pal, &real);
            let slots: Vec<BoxSlot> = g.box_slots.iter().copied().filter(|s| crate::buildings::parts::is_stack_tier(s.tier)).collect();
            if slots.is_empty() {
                continue;
            }
            let ground = slots.iter().map(|s| s.at.y).fold(f32::INFINITY, f32::min);
            // A full yard: a box in every place it has room for.
            let room = stack_room(&slots);
            let boxes: Vec<(bool, Option<u16>)> = (0..room).map(|k| (true, Some(2 * k as u16))).collect();
            let laid = stand_boxes(&boxes, &slots);
            assert_eq!(laid.len(), room, "{style:?}: every box within its room is drawn");
            let top = laid.iter().map(|x| x.1.y + crate::CONTAINER_H - ground).fold(0.0f32, f32::max);
            assert!(top <= top_allowed + 0.01, "{style:?} on {:.0} m2: stacked {top:.1} m high (at most {MAX_STACK_TIERS} boxes, {top_allowed:.1} m)", lot.area());
        }
    }
}

/// [r13-detail] Styles draw the lines and poles but leave the washing to
/// the household layer: Brick Row's yards, garden lawns, lantern alleys
/// and laundry poles leave `WashLine`s, each a short, finite line over the
/// lot, and no garment (a Tarp panel on a wire) is baked in near detail.
#[test]
fn styles_leave_wash_lines_not_washing() {
    use super::coplanar_tests::test_lots;
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = test_lots(LandUse::Residential)[0].clone();
    let mut with_lines = Vec::new();
    for style in [Style::BrickRow, Style::GardenHouse, Style::AlleyWalkups, Style::LanternShophouse, Style::TinShacks, Style::PatchStack] {
        let mut n = 0;
        for seed in 0..6u64 {
            for floors in [2u8, 4, 6] {
                let g = generate_styled_extras(&lot, LandUse::Residential, floors, Tier::Low, 0.6, 40 + seed, style, &rules, &pal, &Extras::default());
                for l in &g.washing {
                    assert!(l.a.is_finite() && l.b.is_finite(), "{style:?}: {l:?}");
                    assert!((0.3..40.0).contains(&l.len()), "{style:?}: line {:.1} m", l.len());
                    assert!(l.a.y > 0.5 && l.a.y < 120.0, "{style:?}: line at {:.1} m", l.a.y);
                    let mid = (l.a + l.b) * 0.5;
                    assert!(lot.polygon.iter().any(|p| p.distance(Vec2::new(mid.x, mid.z)) < 60.0), "{style:?}: line off the lot");
                }
                n += g.washing.len();
            }
        }
        if n > 0 {
            with_lines.push(style);
        }
    }
    assert!(with_lines.len() >= 3, "styles leave lines for the washing: {with_lines:?}");
}

/// [r19-port2] (Harvey F15, F10/F11) A port with real boxes lays out its
/// eight loading bays, five or six depot bays for its own lorries and its one-way
/// truck road (five points: in-gate, up to the quay, under the crane,
/// along the quay, out-gate), none of them over the stacks, which still
/// hold at least 60; a container yard lays three loading bays, then depot
/// bays where its front row has room.
#[test]
fn a_port_lays_out_depot_bays_and_a_truck_road_round_its_stacks() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let real = Extras { real_boxes: true, ..Extras::default() };
    // A shipping port's footprint, 96 x 56, fronting the street at low v.
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-300.0, -40.0), Vec2::new(300.0, -40.0)], 1, 1);
    let poly = vec![Vec2::new(-48.0, -38.0), Vec2::new(48.0, -38.0), Vec2::new(48.0, 18.0), Vec2::new(-48.0, 18.0)];
    let lot = nd_sim::zoning::make_lot(ZoneId::default(), LandUse::Industrial, poly, Vec2::new(0.0, -10.0), &roads).expect("a port lot");
    let g = generate_styled_extras(&lot, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, Style::ShippingPort, &rules, &pal, &real);
    let of = |t: u8| g.box_slots.iter().filter(|s| s.tier == t).count();
    assert_eq!(of(crate::BAY_TIER), 8, "loading bays (depot bays {}, road {}, lot {:?})", of(crate::PARK_TIER), of(crate::QUAY_TIER), lot.polygon);
    assert!((5..=6).contains(&of(crate::PARK_TIER)), "depot bays: {}", of(crate::PARK_TIER));
    assert_eq!(of(crate::QUAY_TIER), 5, "the truck road's points");
    let stacks: Vec<BoxSlot> = g.box_slots.iter().copied().filter(|s| crate::is_stack_tier(s.tier)).collect();
    assert!(crate::buildings::parts::stack_room(&stacks) >= 60, "room {}", crate::buildings::parts::stack_room(&stacks));
    // No bay stands on a stack, and the road keeps clear of both.
    let bays: Vec<&BoxSlot> = g.box_slots.iter().filter(|s| s.tier == crate::BAY_TIER || s.tier == crate::PARK_TIER).collect();
    for b in &bays {
        for s in &stacks {
            let d = glam::Vec2::new(b.at.x - s.at.x, b.at.z - s.at.z).length();
            assert!(d > 3.0, "a bay at {:?} on a stack at {:?}", b.at, s.at);
        }
    }
    let road: Vec<glam::Vec2> = g.box_slots.iter().filter(|s| s.tier == crate::QUAY_TIER).map(|s| glam::Vec2::new(s.at.x, s.at.z)).collect();
    for w in road.windows(2) {
        for k in 0..=20 {
            let p = w[0].lerp(w[1], k as f32 / 20.0);
            for s in &stacks {
                assert!((glam::Vec2::new(s.at.x, s.at.z) - p).length() > 2.5, "the road at {p:?} runs through a stack at {:?}", s.at);
            }
        }
    }
    // A container yard: three loading bays first, then depot bays.
    let zone = vec![glam::Vec2::new(-100.0, -20.0), glam::Vec2::new(100.0, -20.0), glam::Vec2::new(100.0, 120.0), glam::Vec2::new(-100.0, 120.0)];
    let all = lots(zone, LandUse::Industrial);
    let big = all.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let g = generate_styled_extras(big, LandUse::Industrial, 1, Tier::Mid, 0.8, 5, Style::ContainerYard, &rules, &pal, &real);
    let n = |t: u8| g.box_slots.iter().filter(|s| s.tier == t).count();
    assert!(n(crate::BAY_TIER) <= 3);
    assert!(n(crate::BAY_TIER) == 3 || n(crate::PARK_TIER) == 0, "depot bays only after the loading bays");
}

/// [r23-fix] A neon tower with no business, tenants or ads to name still
/// carries its neon: plain tubes on the boards and blades (since r22-signs
/// those boards were left bare and the style lost its look).
#[test]
fn a_neon_tower_keeps_its_neon_with_nothing_to_name() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = many_lots(LandUse::Commercial);
    let lot = lots.iter().max_by(|a, b| polygon_area(&a.polygon).abs().total_cmp(&polygon_area(&b.polygon).abs())).unwrap();
    // A home's land use: the sign plan's boards carry nothing at all.
    let g = generate_styled(lot, LandUse::Residential, 8, Tier::Mid, 0.9, 3, Style::NeonTower, &rules, &pal);
    let lit_front = g.get(Surface::Glow).positions.iter().zip(&g.get(Surface::Glow).colors).filter(|(p, c)| p[1] > 5.0 && c[0] + c[1] + c[2] > 1.5 && c[3] < WINDOW_LIGHT_MARK).count();
    assert!(lit_front > 200, "neon over the ground floor: {lit_front} bright vertices");
}

/// [r25-flags] (PT30-3, Harvey: "billboard is clipping the front of this
/// building columns") A board on a facade is mounted clear of what stands
/// out of the wall under it. The facade's real outline is measured: a wall
/// with 0.6 m fins (the retail block's) has 0.6 m of relief under a board
/// that crosses them, none between them, and none where the fins stop
/// below the board; the old mount (0 to 0.36 m off the wall) was inside it.
#[test]
fn a_board_is_mounted_clear_of_the_facades_relief() {
    use super::parts::{facade_relief, roof_clutter_height, SCREEN_REACH};
    let lots = lots(vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)], LandUse::Commercial);
    let f = Frame::from_lot(&lots[0]);
    let face = Face::from_edge(Vec2::new(-10.0, -5.0), Vec2::new(10.0, -5.0));
    let mut g = Geometry::default();
    // The wall behind the face, and fins every 4 m, 7 m high, 0.6 m out.
    f.bx(&mut g, Surface::Concrete, 0.0, 5.0, -3.0, Vec3::new(20.0, 10.0, 4.0), [0.5; 3]);
    let bare = facade_relief(&g, &f, &face, 0.0, 5.0, 8.0, 3.0, 1.5);
    assert!(bare < 0.03, "a bare wall has no relief: {bare}");
    for k in -2..=2 {
        face.bx(&mut g, &f, Surface::Concrete, k as f32 * 4.0, 3.5, 0.3, Vec3::new(0.35, 7.0, 0.6), [0.6; 3]);
    }
    let across = facade_relief(&g, &f, &face, 0.0, 5.0, 8.0, 3.0, 1.5);
    assert!((across - 0.6).abs() < 0.01, "the fins' depth under a board that crosses them: {across}");
    assert!(across > 0.36, "the old mount (0.36 m) was inside the fins");
    assert!(across <= SCREEN_REACH);
    let between = facade_relief(&g, &f, &face, 2.0, 5.0, 3.0, 3.0, 1.5);
    assert!(between < 0.03, "between two fins: {between}");
    let above = facade_relief(&g, &f, &face, 0.0, 9.0, 8.0, 1.5, 1.5);
    assert!(above < 0.03, "over the fins' heads: {above}");
    // Something deeper than an arm's reach reads as the reach or more (no board).
    face.bx(&mut g, &f, Surface::Concrete, 0.0, 5.0, 1.0, Vec3::new(1.0, 1.0, 2.0), [0.6; 3]);
    assert!(facade_relief(&g, &f, &face, 0.0, 5.0, 8.0, 3.0, SCREEN_REACH + 0.5) > SCREEN_REACH);
    // A roof board's legs clear the tank under it: a 3 m tank on a roof at 10 m.
    let roof = Face::from_edge(Vec2::new(-4.0, 0.0), Vec2::new(4.0, 0.0));
    assert!(roof_clutter_height(&g, &f, &roof, 10.0, 8.0) < 0.1, "an empty roof");
    f.bx(&mut g, Surface::Metal, 1.0, 11.5, 0.2, Vec3::new(2.0, 3.0, 2.0), [0.4; 3]);
    let under = roof_clutter_height(&g, &f, &roof, 10.0, 8.0);
    assert!((under - 3.0).abs() < 0.01, "{under}");
}

/// [r25-flags] (PT30-1) Trees on a crag are short: full height on easy
/// ground, 0.4 of it on a 1-in-1 slope.
#[test]
fn trees_on_steep_ground_are_short() {
    use super::park::steep_tree_scale;
    assert_eq!(steep_tree_scale(|_| 3.0, Vec2::ZERO), 1.0);
    assert_eq!(steep_tree_scale(|p| p.x * 0.2, Vec2::ZERO), 1.0);
    let mid = steep_tree_scale(|p| p.x * 0.6, Vec2::ZERO);
    assert!(mid > 0.65 && mid < 0.8, "{mid}");
    assert_eq!(steep_tree_scale(|p| p.x * 0.7 + p.y * 0.8, Vec2::ZERO), 0.4);
    // [r31-faraway] (r25-flags review) Short, but not wider than tall:
    // the smallest crag tree of each kind (height range low end x 0.4)
    // against the widest crown (radius range high end).
    let c = super::park::steep_crown_scale(0.4);
    // ([r34-trees] fix pass 2: the crag's crowns are 0.15-0.21 x and
    // 0.24-0.32 x its 12-22 m heights.)
    for (h, r) in [(10.0, 2.4), (12.0, 12.0 * 0.21), (12.0, 12.0 * 0.32)] {
        let (tall, wide) = (h * 0.4, 2.0 * r * c);
        // (It was 0.53 for the round tree: a 4.8 m tree with a 9 m crown.)
        assert!(tall / wide >= 0.8, "{tall} m tall, {wide} m wide");
    }
    // A full-grown round tree's shape is the same on the level.
    assert_eq!(super::park::steep_crown_scale(1.0), 1.0);
}

/// [r25-tall] (Harvey flag 10) Nothing built on dear land is drawn in a
/// bottom-tier style: not the cheap tier's own menu, not a Kowloon or
/// Shantytown district's, not a stack developer's box home. Off dear land
/// the Stacks are built as before.
#[test]
fn no_bottom_tier_style_on_dear_land() {
    use nd_sim::districts::Look;
    let rules = BuildingRules::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Residential);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    assert!(choose::bottom_tier(Style::Stacks) && choose::bottom_tier(Style::WalledCity) && choose::bottom_tier(Style::Shacks) && choose::bottom_tier(Style::TinShacks));
    assert!(!choose::bottom_tier(Style::Tenement) && !choose::bottom_tier(Style::PencilTower));
    let prime = Extras { prime_site: true, ..Extras::default() };
    let (mut cheap_stacks, mut slum_before) = (0, 0);
    for seed in 0..400u64 {
        for (floors, tier) in [(1u8, Tier::Low), (4, Tier::Low), (9, Tier::Mid)] {
            for look in [None, Some(Look::Kowloon), Some(Look::Patchwork)] {
                let before = choose_style(lot, LandUse::Residential, floors, tier, seed, &rules, &Extras { look, ..Extras::default() });
                slum_before += choose::bottom_tier(before) as u32;
                cheap_stacks += (before == Style::Stacks) as u32;
                let s = choose_style(lot, LandUse::Residential, floors, tier, seed, &rules, &Extras { look, ..Extras { prime_site: true, ..Extras::default() } });
                assert!(!choose::bottom_tier(s), "{s:?} on dear land ({floors} floors, {tier:?}, {look:?}, seed {seed})");
                // What was not bottom-tier is left as it was.
                if !choose::bottom_tier(before) {
                    assert_eq!(s, before);
                }
            }
        }
    }
    assert!(cheap_stacks > 100 && slum_before > 1000, "off dear land the Stacks and the slum looks are built as before: {cheap_stacks}, {slum_before}");
    // A stack developer's boxes do not make it the Stacks either.
    let mut c = nd_sim::containers::Containers::default();
    let ids: Vec<_> = (0..12).map(|k| test_box(&mut c, (k % 10) as u8, 1000 + k, k % 3 == 0, (k % 15) as i32)).collect();
    let home = nd_sim::BuildingId::default();
    c.homes.insert(home, nd_sim::containers::BoxHome { want: 12, boxes: ids, done: true });
    let s = choose_style(lot, LandUse::Residential, 3, Tier::Low, 7, &rules, &Extras { boxes_of: Some((&c, home, 0)), ..prime });
    assert!(!choose::bottom_tier(s), "{s:?}");
}

/// [r25-dense fix pass] Split flats (cages, washing, air conditioners) and
/// rooftop storeys are drawn on every residential style, not only the
/// walk-up tenement (none of the split blocks in Harvey's cities were
/// tenements, so they looked as before).
#[test]
fn split_and_rooftop_blocks_are_drawn_on_every_style() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let zone = vec![Vec2::new(-100.0, -20.0), Vec2::new(100.0, -20.0), Vec2::new(100.0, 120.0), Vec2::new(-100.0, 120.0)];
    let lots = lots(zone, LandUse::Residential);
    let lot = lots.iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let draw = |style: Style, split: u8, rooftop: u8, floors: u8| generate_styled_extras(lot, LandUse::Residential, floors, Tier::Mid, 0.8, 7, style, &rules, &pal, &Extras { split, rooftop, ..Extras::default() });
    let top = |g: &Geometry| g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0f32, f32::max);
    for style in [Style::Brutalist, Style::BalconySlab, Style::Courtyard] {
        let plain = draw(style, 0, 0, 6);
        let split = draw(style, 2, 0, 6);
        check_mesh(&split, "split");
        assert!(split.triangle_count() > plain.triangle_count(), "{style:?}: cages and air conditioners");
        assert!(split.washing.len() > plain.washing.len(), "{style:?}: washing poles");
        let roof = draw(style, 0, 1, 6);
        check_mesh(&roof, "rooftop");
        assert!(roof.triangle_count() > draw(style, 0, 0, 5).triangle_count(), "{style:?}: rooms on the roof");
        // (Roof gear on some styles stands as high as the rooms.)
        assert!(top(&roof) >= top(&draw(style, 0, 0, 5)), "{style:?}: the rooms stand on the roof, not under it");
    }
}
