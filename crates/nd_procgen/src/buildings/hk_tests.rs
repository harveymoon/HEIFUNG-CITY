//! [r4-style] The Hong Kong detail pass (buildings/hk.rs) and the detail
//! layers it draws into.

use super::coplanar_tests::{clash_list, test_lots};
use super::*;
use crate::surface::Lod;

const HK: [Style; 2] = [Style::WalledCity, Style::PencilTower];

fn draw(lot: &Lot, style: Style, floors: u8, tier: Tier, condition: f32, seed: u64) -> Geometry {
    let extras = Extras { dynamic_lights: true, ..Extras::default() };
    generate_styled_extras(lot, LandUse::Residential, floors, tier, condition, seed, style, &BuildingRules::default(), &Palette::default(), &extras)
}

/// Every Hong Kong block and tower has its near detail (frames, AC units)
/// and its mid detail (shutter drums, awnings, cages), drawn the same every
/// time from its seed, and no glow ever goes into a detail layer: the lit
/// windows and signs read from across the city.
#[test]
fn hong_kong_styles_draw_detail_layers_deterministically() {
    let lots = test_lots(LandUse::Residential);
    for style in HK {
        for floors in [4u8, 8, 14] {
            for tier in [Tier::Low, Tier::Mid, Tier::High] {
                let g = draw(&lots[0], style, floors, tier, 0.6, 7 + floors as u64);
                assert!(g.detail_triangle_count(Lod::Near) > 0, "{style:?} {floors} {tier:?}: no near detail");
                assert!(g.detail_triangle_count(Lod::Mid) > 0, "{style:?} {floors} {tier:?}: no mid detail");
                for l in Lod::DETAIL {
                    assert!(g.detail_iter(l).all(|(s, _)| !s.is_mark()), "{style:?}: glow in the {l:?} layer");
                }
                assert!(g == draw(&lots[0], style, floors, tier, 0.6, 7 + floors as u64), "{style:?} {floors} {tier:?}: not the same twice");
            }
        }
    }
}

/// The styles that do not dress themselves draw no detail layers but the
/// shared windows' depth ([r20-photo]: reveals in Matte, sills in
/// Concrete): their base meshes are what they were.
#[test]
fn other_styles_draw_no_detail() {
    let lots = test_lots(LandUse::Residential);
    for style in [Style::Tenement, Style::TwinSlab, Style::Stacks, Style::CapsuleHotel] {
        let g = draw(&lots[0], style, 8, Tier::Mid, 0.6, 3);
        for l in Lod::DETAIL {
            for (s, _) in g.detail_iter(l) {
                // [r20-arch] Every style now has the shared footing, blank
                // wall and roof gear passes' detail too: only never glow.
                assert!(!s.is_mark(), "{style:?} drew {s:?} detail");
            }
        }
    }
}

/// The detail is most of a Hong Kong tower's triangles but stays in
/// budget: a 14-floor tower on the largest test lot, base plus detail,
/// under 60k triangles, and the base (what is drawn from afar) a fraction
/// of it. A city repeats these by the hundred.
#[test]
fn hong_kong_detail_stays_in_budget() {
    let lots = test_lots(LandUse::Residential);
    for style in HK {
        for tier in [Tier::Low, Tier::Mid, Tier::High] {
            let g = draw(&lots[0], style, 14, tier, 0.4, 11);
            let (base, mid, near) = (g.base_triangle_count(), g.detail_triangle_count(Lod::Mid), g.detail_triangle_count(Lod::Near));
            assert!(base + mid + near < 60_000, "{style:?} {tier:?}: {base} + {mid} + {near} triangles");
            assert!(near > base / 2, "{style:?} {tier:?}: near detail {near} against a base of {base}");
        }
    }
}

/// No detail part z-fights on a wall of the building it is on: the wall
/// clashes with the detail drawn are the wall clashes of the base alone.
/// (Roof tops are left out: `antenna_forest`, now mid detail, has always
/// let two tanks' lids meet at one height.)
#[test]
fn hong_kong_detail_adds_no_coplanar_faces() {
    let lots = test_lots(LandUse::Residential);
    for style in HK {
        for lot in lots.iter().take(3) {
            for floors in [4u8, 9, 14] {
                for tier in [Tier::Low, Tier::High] {
                    let g = draw(lot, style, floors, tier, 0.5, 42 + floors as u64);
                    let mut bare = g.clone();
                    bare.detail = Default::default();
                    let walls = |g: &Geometry| clash_list(g).into_iter().filter(|c| c.normal[1].abs() < 0.5).collect::<Vec<_>>();
                    let (all, base) = (walls(&g), walls(&bare));
                    assert!(all.len() == base.len(), "{style:?} {floors} {tier:?}: {} new clashes, e.g. {}", all.len() - base.len(), all.iter().find(|c| !base.iter().any(|b| b.what == c.what)).map_or(String::new(), |c| c.what.clone()));
                }
            }
        }
    }
}

/// Nothing hangs far out over the street: every detail vertex is within
/// 2.2 m of the lot (awnings and signs reach out over the pavement).
#[test]
fn hong_kong_detail_stays_by_its_lot() {
    let lots = test_lots(LandUse::Residential);
    for style in HK {
        for lot in lots.iter().take(4) {
            for floors in [4u8, 12] {
                let g = draw(lot, style, floors, Tier::Low, 0.3, 5);
                for l in Lod::DETAIL {
                    for (s, m) in g.detail_iter(l) {
                        for p in &m.positions {
                            let q = glam::Vec2::new(p[0], p[2]);
                            let off = if nd_sim::zoning::point_in_polygon(q, &lot.polygon) { 0.0 } else { parts::distance_to_boundary(q, &lot.polygon) };
                            assert!(off < 2.2, "{style:?} {floors}: a {s:?} vertex {off:.2} m off the lot");
                        }
                    }
                }
            }
        }
    }
}

/// A Hong Kong block coming down is cut as one: its detail folded into the
/// base, no AC unit left in the air over the cut.
#[test]
fn a_demolished_block_has_no_detail_left_standing() {
    let lots = test_lots(LandUse::Residential);
    let extras = Extras { demolition: Some(0.7), ..Extras::default() };
    for style in HK {
        let g = generate_styled_extras(&lots[0], LandUse::Residential, 12, Tier::Low, 0.3, 9, style, &BuildingRules::default(), &Palette::default(), &extras);
        assert!(!g.has_detail(), "{style:?}");
    }
}

/// Moving and weathering a geometry carry the detail layers along.
#[test]
fn detail_layers_follow_the_base() {
    let lots = test_lots(LandUse::Residential);
    let g = draw(&lots[0], Style::PencilTower, 10, Tier::Low, 0.3, 4);
    let mut up = g.clone();
    crate::terrain::raise_geometry(&mut up, 3.0);
    let lowest = |g: &Geometry| g.detail_iter(Lod::Near).flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(f32::MAX, f32::min);
    assert!((lowest(&up) - lowest(&g) - 3.0).abs() < 1e-3);
    let mut merged = Geometry::default();
    merged.append(&g);
    merged.append(&g);
    assert_eq!(merged.detail_triangle_count(Lod::Near), 2 * g.detail_triangle_count(Lod::Near));
    // A low tier tower is drawn weathered: its detail too.
    assert!(g.detail_iter(Lod::Near).all(|(s, _)| s.worn().is_none()), "unweathered surface left in the near layer");
}

/// [r46-estates] A lamp post set on its pad gives its light from its lantern.
#[test]
fn a_lamps_light_goes_up_with_its_post() {
    let mut g = Geometry::default();
    parts::lamp_post_world(&mut g, Vec2::new(2.0, 1.0), 3.6, [1.0, 0.9, 0.7]);
    crate::terrain::raise_geometry(&mut g, 13.0);
    let bowl = g.get(crate::surface::Surface::Glow).positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    assert_eq!(g.lamps.len(), 1);
    assert!((bowl - g.lamps[0].y).abs() < 0.3, "light at {}, lantern at {bowl}", g.lamps[0].y);
}

/// Every vertex of a geometry, base and detail layers, as (lot-local
/// point, height).
fn all_points(g: &Geometry, f: &Frame) -> Vec<(Vec2, f32)> {
    let layers = std::iter::once(g.parts.as_slice()).chain(g.detail.iter().map(|l| l.as_slice()));
    layers.flat_map(|l| l.iter()).flat_map(|m| m.positions.iter()).map(|p| (f.to_local(Vec2::new(p[0], p[2])), p[1])).collect()
}

/// Strictly inside an axis-aligned box `(lo, hi)`, `e` in from its sides.
fn inside_box(p: Vec2, lo: Vec2, hi: Vec2, e: f32) -> bool {
    p.x > lo.x + e && p.x < hi.x - e && p.y > lo.y + e && p.y < hi.y - e
}

/// [r41-districts] (fix) The signs and the bamboo scaffolds hang out over
/// the street, never across a gap inside the lot: two blocks either side
/// of a 2.6-3.4 m alley (as `AlleyWalkups` and the walled blocks draw them)
/// and a block 1.5 m behind one of them (room for its cages and AC units), every face dressed by
/// `flat_windows_on` (the district styles' dressing) on a worn, cheap block (the most signs and scaffolds):
/// no vertex of one cell's dressing enters another cell. And the street
/// fronts do get signs reaching out and, now and then, a scaffold.
#[test]
fn street_signs_and_scaffolds_never_reach_into_another_cell() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = test_lots(LandUse::Residential);
    let lot = &lots[0];
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(Tier::Low), palette: &pal };
    let (mut signs, mut scaffolds) = (0, 0);
    for seed in 0..48u64 {
        let c = Ctx::new(lot, Style::WalledCity, LandUse::Residential, 8, Tier::Low, 0.0, seed, Finish { ..finish }, &Extras::default());
        let (lo, hi) = parts::bounds(&c.poly);
        assert!(hi.x - lo.x > 16.0 && hi.y - lo.y > 21.0, "the test lot is too small");
        let aw = 2.6 + 0.8 * (seed % 5) as f32 / 4.0;
        let mid = (lo.x + hi.x) * 0.5;
        let boxes = [
            (Vec2::new(lo.x, lo.y), Vec2::new(mid - aw * 0.5, lo.y + 12.0)),
            (Vec2::new(mid + aw * 0.5, lo.y), Vec2::new(hi.x, lo.y + 12.0)),
            (Vec2::new(lo.x, lo.y + 13.5), Vec2::new(mid - aw * 0.5, lo.y + 21.0)),
        ];
        let fh = 3.0;
        for (i, (blo, bhi)) in boxes.iter().enumerate() {
            let cell = parts::rect((blo.x + bhi.x) * 0.5, (blo.y + bhi.y) * 0.5, (bhi.x - blo.x) * 0.5, (bhi.y - blo.y) * 0.5);
            for face in c.faces(&cell) {
                let mut g = Geometry::default();
                let mut rng = nd_sim::rng_for(seed, i as u64);
                hk::flat_windows_on(&mut g, &c, &mut rng, &face, fh, 7, fh, 1.7, 0.4, 0.3, hk::FlatDress { more_ac: 0.3, ledge_below: false, deep: true }, None);
                for (p, y) in all_points(&g, &c.frame) {
                    for (j, (olo, ohi)) in boxes.iter().enumerate() {
                        assert!(j == i || y > 8.0 * fh || !inside_box(p, *olo, *ohi, 0.02), "seed {seed}: cell {i}'s face {:?} dressing reaches into cell {j} at {p} (y {y:.1})", face.out);
                    }
                }
                if hk::street_front(&c, &face) {
                    signs += all_points(&g, &c.frame).iter().filter(|(p, _)| (*p - face.a).dot(face.out) > 1.5).count().min(1);
                    scaffolds += g.detail_iter(Lod::Near).filter(|(s, _)| *s == Surface::Wood).count();
                }
            }
        }
    }
    assert!(signs > 10, "only {signs} street fronts with signs");
    assert!(scaffolds > 0, "no scaffold on any street front");
}

/// [r41-districts] (fix) A roof hut and tank go where nothing stands yet:
/// a stair hut drawn on a roof first is never built into.
#[test]
fn roof_huts_keep_clear_of_what_stands_on_the_roof() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = test_lots(LandUse::Residential);
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(Tier::Low), palette: &pal };
    let mut huts = 0;
    for seed in 0..40u64 {
        let c = Ctx::new(&lots[0], Style::WalledCity, LandUse::Residential, 8, Tier::Low, 0.2, seed, Finish { ..finish }, &Extras::default());
        let (lo, _) = parts::bounds(&c.poly);
        let roof = parts::rect(lo.x + 7.0, lo.y + 7.0, 6.0, 6.0);
        let y = 20.0;
        // The stair hut: 3 m square, somewhere on the roof.
        let at = Vec2::new(lo.x + 4.0 + (seed % 7) as f32, lo.y + 4.0 + (seed % 5) as f32 * 1.4);
        let mut g = Geometry::default();
        c.frame.bx(&mut g, Surface::Concrete, at.x, y + 1.3, at.y, Vec3::new(3.0, 2.6, 3.0), [0.5; 3]);
        let before = all_points(&g, &c.frame).len();
        hk::roof_huts(&mut g, &c, &roof, y);
        let pts = all_points(&g, &c.frame);
        huts += (pts.len() > before) as i32;
        let (slo, shi) = (at - Vec2::splat(1.5), at + Vec2::splat(1.5));
        let cut = |p: &Vec2, h: &f32| *h > y + 0.05 && *h < y + 2.55 && inside_box(*p, slo, shi, 0.01);
        // The stair hut's own corners are not in it (strictly); anything
        // else in it is the new hut's or tank's.
        assert!(!pts.iter().any(|(p, h)| cut(p, h)), "seed {seed}: a hut or tank built into the stair hut");
    }
    assert!(huts > 10, "only {huts} roofs got a hut or tank");
}
